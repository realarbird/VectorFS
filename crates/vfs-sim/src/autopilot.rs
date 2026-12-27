//! Autopilot acts through the same control surfaces and engine as manual input.
use crate::{error::SimError, guide, types::*};
use vfs_core::{fdlibm::oracle as fdlibm, math::*};
#[derive(Debug, Clone)]
pub struct PID {
    pub integral: f64,
    last: Option<f64>,
    kp: f64,
    ki: f64,
    kd: f64,
    limit: f64,
    minimum: f64,
}
impl PID {
    pub fn new(kp: f64, ki: f64, kd: f64, limit: f64) -> Self {
        Self::with_minimum(kp, ki, kd, limit, -limit)
    }
    pub fn with_minimum(kp: f64, ki: f64, kd: f64, limit: f64, minimum: f64) -> Self {
        Self { integral: 0.0, last: None, kp, ki, kd, limit, minimum }
    }
    pub fn reset(&mut self) {
        self.integral = 0.0;
        self.last = None;
    }
    pub fn update(&mut self, error: f64, dt: f64) -> f64 {
        self.update_with_feed_forward(error, dt, 0.0)
    }
    pub fn update_with_feed_forward(&mut self, error: f64, dt: f64, feed_forward: f64) -> f64 {
        self.update_with_gain(self.kp, error, dt, feed_forward)
    }
    /// With `kp` in place of the controller's own.
    fn update_with_gain(&mut self, kp: f64, error: f64, dt: f64, feed_forward: f64) -> f64 {
        let rate = match self.last {
            None => 0.0,
            Some(last) => (error - last) / dt,
        };
        self.last = Some(error);
        let next = clamp(
            self.integral + error * dt,
            -self.limit / max(self.ki, 1e-6),
            self.limit / max(self.ki, 1e-6),
        );
        let raw = kp * error + self.ki * next + self.kd * rate + feed_forward;
        let out = clamp(raw, self.minimum, self.limit);
        let sign = |x: f64| {
            if x == 0.0 {
                x
            } else if x > 0.0 {
                1.0
            } else {
                -1.0
            }
        };
        if raw == out || sign(error) != sign(raw - out) {
            self.integral = next;
        }
        out
    }
}
/// The heading hold's gain on the bank's error.
const BANK_GAIN: f64 = 2.5;
/// With the strip group: the airplane's own yaw and roll swing grows under 70 kt with the whole of it
/// (m7-strip-heading-hold.md, option 1).
const STRIPS_BANK_GAIN: f64 = 1.25;
/// The bank asked for by each degree of heading.
const HEADING_GAIN: f64 = 1.4;
/// With the strip group it's this at 55 kt and under and the whole of it at 65 kt and over, on a straight
/// line between. Near the stall the swing grows on the half bank gain too (the same note, "One more law").
const STRIPS_SLOW_HEADING_GAIN: f64 = 0.85;
#[cfg(test)]
thread_local! {
    /// Test-only: a bank gain and a heading gain, the same at every airspeed, in place of the aircraft's,
    /// to compare them on the strips.
    pub(crate) static GAINS_OVER: std::cell::Cell<Option<[f64; 2]>> = const { std::cell::Cell::new(None) };
}
/// Whether `a` flies on the strips. It's asked at each use and kept nowhere, so that no reset, replay or
/// change of the aircraft can leave another's gains behind.
fn on_strips(a: &AircraftDefinition) -> bool {
    a.flight_model.as_ref().is_some_and(|m| m.strips.is_some())
}
fn bank_gain(strips: bool) -> f64 {
    #[cfg(test)]
    if let Some([gain, _]) = GAINS_OVER.with(std::cell::Cell::get) {
        return gain;
    }
    if strips { STRIPS_BANK_GAIN } else { BANK_GAIN }
}
/// The heading's gain at an indicated airspeed of `ias`, m/s.
pub(crate) fn heading_gain(strips: bool, ias: f64) -> f64 {
    const KT: f64 = 1852.0 / 3600.0;
    #[cfg(test)]
    if let Some([_, gain]) = GAINS_OVER.with(std::cell::Cell::get) {
        return gain;
    }
    if !strips {
        return HEADING_GAIN;
    }
    let share = clamp((ias / KT - 55.0) / 10.0, 0.0, 1.0);
    STRIPS_SLOW_HEADING_GAIN + (HEADING_GAIN - STRIPS_SLOW_HEADING_GAIN) * share
}
/// How the vertical modes aim the nose (docs/design/m7-altitude-hold.md). A recording names the one it
/// was flown by, so an old one still replays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Law {
    /// The climb asked for, and the angle of attack there was when the autopilot came on. At any other
    /// airspeed it settles off its altitude.
    #[default]
    KeptAngle,
    /// The kept angle follows what the climb flown is short of the climb asked for.
    FollowedAngle,
}
impl Law {
    /// What a game that flies the newest starts its flights on.
    pub const NEWEST: Self = Self::FollowedAngle;
    /// Its number in a recording's header.
    pub fn number(self) -> u32 {
        match self {
            Self::KeptAngle => 1,
            Self::FollowedAngle => 2,
        }
    }
    pub fn numbered(number: u32) -> Option<Self> {
        [Self::KeptAngle, Self::FollowedAngle].into_iter().find(|law| law.number() == number)
    }
}
/// How long the kept angle takes to follow the climb's error, seconds: between the pitch's 2 to 3 and
/// the altitude's 22.
const ANGLE_FOLLOWS_S: f64 = 5.0;
#[cfg(test)]
thread_local! {
    /// Test-only: the time in place of [`ANGLE_FOLLOWS_S`], to show what others would do.
    pub(crate) static ANGLE_FOLLOWS_OVER: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
fn angle_follows() -> f64 {
    #[cfg(test)]
    if let Some(seconds) = ANGLE_FOLLOWS_OVER.with(std::cell::Cell::get) {
        return seconds;
    }
    ANGLE_FOLLOWS_S
}
/// The pitch the vertical modes may ask for, radians.
const LOWEST_PITCH: f64 = -10.0 * DEG;
const HIGHEST_PITCH: f64 = 15.0 * DEG;
/// Where the airspeed isn't held, [`Law::FollowedAngle`] keeps to this angle of attack, radians, or a
/// climb that the power can't give would take it to the stall. It's 62 kt at full weight, flaps up.
const HIGHEST_ALPHA: f64 = 10.0 * DEG;
/// The climb it asks for goes from all of it, this far under that angle, to none of it there.
const CLIMB_FADES: f64 = 3.0 * DEG;
/// The slowest airspeed a climb's angle is worked out at, m/s.
const SLOWEST_TAS: f64 = 25.0;
#[derive(Debug, Clone)]
pub struct Autopilot {
    law: Law,
    roll: PID,
    pitch: PID,
    speed: PID,
    active: bool,
    reference: Option<Controls>,
    /// The wing's angle the pitch is aimed by: the angle of attack at switch-on, and on
    /// [`Law::FollowedAngle`] what it has followed to since.
    alpha: f64,
}
impl Default for Autopilot {
    fn default() -> Self {
        Self {
            law: Law::default(),
            roll: PID::new(BANK_GAIN, 0.15, 0.4, 0.7),
            pitch: PID::new(3.2, 0.35, 0.55, 0.65),
            speed: PID::with_minimum(0.07, 0.012, 0.0, 1.0, 0.0),
            active: false,
            reference: None,
            alpha: 0.0,
        }
    }
}
impl Autopilot {
    pub fn new() -> Self {
        Self::default()
    }
    /// The law it flies by, which a reset leaves as it is.
    pub fn law(&self) -> Law {
        self.law
    }
    pub(crate) fn set_law(&mut self, law: Law) {
        self.law = law;
    }
    pub fn reset(&mut self) {
        self.roll.reset();
        self.pitch.reset();
        self.speed.reset();
        self.active = false;
        self.reference = None;
    }
    /// The controls at `s`, always with the gains of an aircraft without the strips, whatever is
    /// flown: it isn't told which. The engine calls `update_on`, which reads them from the aircraft.
    pub fn update(
        &mut self,
        command: &mut AutopilotCommand,
        input: &Controls,
        s: &SensorFrame,
        dt: f64,
    ) -> Result<Controls, SimError> {
        self.update_with(false, command, input, s, dt)
    }
    /// The controls for `a` at `s`.
    pub(crate) fn update_on(
        &mut self,
        a: &AircraftDefinition,
        command: &mut AutopilotCommand,
        input: &Controls,
        s: &SensorFrame,
        dt: f64,
    ) -> Result<Controls, SimError> {
        self.update_with(on_strips(a), command, input, s, dt)
    }
    fn update_with(
        &mut self,
        strips: bool,
        command: &mut AutopilotCommand,
        input: &Controls,
        s: &SensorFrame,
        dt: f64,
    ) -> Result<Controls, SimError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(SimError::InvalidTimestep);
        }
        // The first law settles off the climb that a slope needs.
        if command.guide.is_some() && self.law != Law::FollowedAngle {
            return Err(SimError::InvalidInput("a guide on the autopilot's first law"));
        }
        if !command.enabled {
            // Switched on again, it isn't still on some earlier line.
            command.guide = None;
            if self.active {
                self.reset();
            }
            return Ok(*input);
        }
        if !self.active {
            self.reference = Some(*input);
            self.alpha = s.alpha;
            self.roll.reset();
            self.pitch.reset();
            self.speed.reset();
            self.active = true;
        }
        let Some(reference) = self.reference else {
            return Err(SimError::InvalidInput("autopilot reference"));
        };
        if s.crashed
            || !s.valid
            || s.weight_on_wheels
            || s.stall > 0.85
            || s.ias < 26.0
            || fdlibm::fabs(s.roll) > 65.0 * DEG
            || fdlibm::fabs(input.elevator - reference.elevator) > 0.3
            || fdlibm::fabs(input.aileron - reference.aileron) > 0.3
            || command.guide.is_some_and(|guide| guide::lets_go(&guide, s))
        {
            command.enabled = false;
            command.guide = None;
            self.reset();
            return Ok(*input);
        }
        let mut output = *input;
        let followed = command.guide.map(|guide| guide::follow(&guide, s));
        if command.heading_hold || followed.is_some() {
            let bank = match followed {
                Some(followed) => followed.bank,
                None => clamp(
                    wrap_pi((command.heading - s.heading) * DEG) * heading_gain(strips, s.ias),
                    -25.0 * DEG,
                    25.0 * DEG,
                ),
            };
            let roll = self.roll.update_with_gain(bank_gain(strips), bank - s.roll, dt, 0.0);
            output.aileron = clamp(reference.aileron + roll, -1.0, 1.0);
            output.rudder = clamp(reference.rudder + 2.5 * s.beta - 0.6 * s.yaw_rate, -1.0, 1.0);
        }
        let slope = followed.and_then(|followed| followed.climb);
        if command.vertical_mode != VerticalMode::Off || slope.is_some() {
            let mut target_vs = if let Some(climb) = slope {
                climb
            } else if command.vertical_mode == VerticalMode::Altitude {
                clamp((command.altitude - s.altitude_indicated) * 0.045, -4.0, 4.0)
            } else {
                clamp(command.vertical_speed, -5.0, 5.0)
            };
            if command.throttle_hold && target_vs > 0.0 {
                target_vs = clamp(target_vs + 0.6 * min(0.0, s.ias - command.airspeed), -2.0, target_vs);
            }
            let guarded = self.law == Law::FollowedAngle && !command.throttle_hold;
            let room = HIGHEST_ALPHA - s.alpha;
            if guarded && target_vs > 0.0 {
                target_vs *= clamp(room / CLIMB_FADES, 0.0, 1.0);
            }
            let climb = fdlibm::atan2(target_vs, max(SLOWEST_TAS, s.tas));
            let aimed = climb + self.alpha;
            let target_pitch = clamp(aimed, LOWEST_PITCH, HIGHEST_PITCH);
            let pitch = self.pitch.update(target_pitch - s.pitch, dt);
            let elevator = reference.elevator + pitch;
            output.elevator = clamp(elevator, -1.0, 1.0);
            if self.law == Law::FollowedAngle {
                let short = climb - fdlibm::atan2(s.vertical_speed, max(SLOWEST_TAS, s.tas));
                let short = if guarded { min(short, room) } else { short };
                // Against a limit it only comes back.
                let highest = aimed >= HIGHEST_PITCH || pitch >= self.pitch.limit || elevator >= 1.0;
                let lowest = aimed <= LOWEST_PITCH || pitch <= self.pitch.minimum || elevator <= -1.0;
                if !(short > 0.0 && highest || short < 0.0 && lowest) {
                    self.alpha =
                        clamp(self.alpha + short * dt / angle_follows(), LOWEST_PITCH, HIGHEST_PITCH);
                }
            }
        }
        if command.throttle_hold {
            output.throttle =
                self.speed.update_with_feed_forward(command.airspeed - s.ias, dt, reference.throttle);
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aircraft::trainer;
    use crate::sensors::read_sensors;
    use crate::terrain::AnalyticTerrain;
    use crate::trim::{InitialCondition, create_state};

    const DT: f64 = 1.0 / 120.0;

    /// What the autopilot reads and is asked for, to see where the kept angle goes.
    #[derive(Clone, Copy)]
    struct Flown {
        law: Law,
        /// Degrees.
        angle_of_attack: f64,
        /// The climb asked for, m/s.
        asked: f64,
        speed_held: bool,
        /// Degrees, where the airplane's pitch doesn't come along. Otherwise it's always the pitch wanted.
        stuck_at: Option<f64>,
        /// Where the elevator was as the autopilot went on.
        elevator: f64,
    }

    /// Level flight asked of the second law, with the throttle left alone, well under 7° of angle of attack.
    const LEVEL: Flown = Flown {
        law: Law::FollowedAngle,
        angle_of_attack: 3.0,
        asked: 0.0,
        speed_held: false,
        stuck_at: None,
        elevator: 0.0,
    };

    impl Flown {
        /// The kept angle, degrees, after each of `climbs`, held for 60 s: the climbs flown, m/s.
        fn after<const N: usize>(self, climbs: [f64; N]) -> [f64; N] {
            let a = trainer();
            let at = InitialCondition { altitude_msl: 1_000.0, airspeed: 46.0, ..Default::default() };
            let env = EnvironmentSnapshot {
                terrain: std::sync::Arc::new(AnalyticTerrain::new(at.lat, at.lon, 0.0)),
                weather: Weather::default(),
                utc: 0.0,
                turbulence_seed: 172,
            };
            let state = create_state(&a, &env, &at, 0.0).unwrap();
            let input = Controls { elevator: self.elevator, ..Default::default() };
            let mut s = read_sensors(&state, &input, &env, &a).unwrap();
            s.alpha = self.angle_of_attack * DEG;
            let mut command = AutopilotCommand {
                enabled: true,
                vertical_mode: VerticalMode::VerticalSpeed,
                vertical_speed: self.asked,
                throttle_hold: self.speed_held,
                airspeed: s.ias,
                ..Default::default()
            };
            let mut ap = Autopilot::new();
            ap.set_law(self.law);
            let after = climbs.map(|climb| {
                s.vertical_speed = climb;
                for _ in 0..7_200 {
                    s.pitch = self
                        .stuck_at
                        .map_or_else(|| clamp(ap.alpha, LOWEST_PITCH, HIGHEST_PITCH), |pitch| pitch * DEG);
                    ap.update(&mut command, &input, &s, DT).unwrap();
                }
                ap.alpha / DEG
            });
            assert!(command.enabled);
            after
        }
    }

    /// In air that it can't climb or sink through, the kept angle goes to the pitch's limit and no
    /// further, so once the air is still it comes off the limit at once.
    #[test]
    fn the_kept_angle_stops_at_the_pitch_s_limits_and_comes_back() {
        let [sinking, climbing] = LEVEL.after([-5.0, 5.0]);
        assert!((sinking - 15.0).abs() < 0.01 && (climbing + 10.0).abs() < 0.01, "{sinking} {climbing}");
        // As fast off the limit as onto it: 0.1 m/s at 46 m/s is 0.12°, a 5 s part of it each second.
        let [_, off] = LEVEL.after([-5.0, 0.1]);
        assert!(off < 15.0 - 1.0 && off > 15.0 - 2.0, "{off}");
        // The limit is on the pitch asked for, so a climb's or a descent's own angle leaves less for it.
        let [up] = Flown { asked: 5.0, ..LEVEL }.after([-5.0]);
        let [down] = Flown { asked: -5.0, ..LEVEL }.after([5.0]);
        assert!(up < 15.0 - 5.0 && down > -10.0 + 5.0, "{up} {down}");
        // And it stops where the pitch controller does, or sooner, the elevator.
        let stuck = Flown { stuck_at: Some(3.0), ..LEVEL };
        let ([up], [down]) = (stuck.after([-5.0]), stuck.after([5.0]));
        assert!(up > 3.0 && up < 15.0 - 1.0 && down < 3.0 && down > -10.0 + 1.0, "{up} {down}");
        let [sooner] = Flown { elevator: 0.6, ..stuck }.after([-5.0]);
        let [lower] = Flown { elevator: -0.6, ..stuck }.after([5.0]);
        assert!(sooner < up - 0.5 && lower > down + 0.5, "{sooner} {up} {lower} {down}");
        // The first law keeps what it had.
        let [first, then] = Flown { law: Law::KeptAngle, ..LEVEL }.after([-5.0, 5.0]);
        assert_eq!(first.to_bits(), then.to_bits());
    }

    /// Where the airspeed isn't held, the second law comes back to 10° of angle of attack, whatever it's
    /// asked for, and asks for less of a climb on the way there.
    #[test]
    fn the_second_law_guards_the_angle_of_attack_unless_the_airspeed_is_held() {
        // Sinking at 11°: from there the kept angle comes down by a 5 s part of 1° each second.
        let slow = Flown { angle_of_attack: 11.0, ..LEVEL };
        let [nose] = slow.after([-0.5]);
        assert!((nose + 1.0).abs() < 0.01, "{nose}");
        // Halfway through the fade, half of the climb is all that it asks for.
        let half = Flown { angle_of_attack: 8.5, asked: 2.5, ..LEVEL };
        let [nose] = half.after([1.25]);
        assert!((nose - 8.5).abs() < 0.01, "{nose}");
        // A descent is asked for in full.
        let [nose] = Flown { asked: -2.5, ..half }.after([-2.5]);
        assert!((nose - 8.5).abs() < 0.01, "{nose}");
        // With the airspeed held, neither: the nose goes up for the climb.
        let [nose] = Flown { speed_held: true, ..slow }.after([-0.5]);
        assert!(nose > 11.0, "{nose}");
        let [nose] = Flown { speed_held: true, ..half }.after([1.25]);
        assert!(nose > 8.6, "{nose}");
        // Nor on the first law, which keeps its angle.
        let [first, then] = Flown { law: Law::KeptAngle, ..slow }.after([-0.5, 0.5]);
        assert_eq!(first.to_bits(), then.to_bits());
    }
}
