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
    /// The same, and it keeps the wing to 60 kt and 10° at every flap stop. Where the airspeed is held it
    /// does so by [`Slowest`], and with no power left by [`Ceiling`]
    /// (docs/design/m8-autopilot-slow-speed-hold.md). Where it isn't, the climb gives way under [`past`],
    /// and then the nose under [`Ceiling`] (docs/design/m8-autopilot-slow-with-spd-off.md).
    SlowestSpeed,
}
impl Law {
    /// What a game that flies the newest starts its flights on.
    pub const NEWEST: Self = Self::SlowestSpeed;
    /// Its number in a recording's header.
    pub fn number(self) -> u32 {
        match self {
            Self::KeptAngle => 1,
            Self::FollowedAngle => 2,
            Self::SlowestSpeed => 3,
        }
    }
    pub fn numbered(number: u32) -> Option<Self> {
        [Self::KeptAngle, Self::FollowedAngle, Self::SlowestSpeed]
            .into_iter()
            .find(|law| law.number() == number)
    }
    /// Whether the kept angle follows the climb. A guide needs that: the first law settles off the climb
    /// that a slope takes.
    pub fn follows(self) -> bool {
        self != Self::KeptAngle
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
/// Where the airspeed isn't held, the laws after the first keep to this angle of attack, radians, or a
/// climb that the power can't give would take it to the stall. It's 62 kt at full weight, flaps up.
const HIGHEST_ALPHA: f64 = 10.0 * DEG;
/// The climb it asks for goes from all of it, this far under that angle, to none of it there.
const CLIMB_FADES: f64 = 3.0 * DEG;
/// The slowest airspeed a climb's angle is worked out at, m/s.
const SLOWEST_TAS: f64 = 25.0;
/// Where the airspeed is held, [`Law::SlowestSpeed`] never aims for less than this, m/s, or than the wing
/// needs to stay at [`HIGHEST_ALPHA`]. The autopilot lets go at 26 m/s, and slowing down in light
/// turbulence the airspeed goes up to 5 kt past the one aimed for.
const SLOWEST_HELD: f64 = 60.0 * KNOT;
/// The most it aims for by that, m/s.
const MOST_ADDED: f64 = 68.0 * KNOT;
/// How long the speed that the wing needs is smoothed over, seconds.
const SLOWEST_FOLLOWS_S: f64 = 2.0;
/// So near to it, m/s, it's there. Else it would stay over 60 kt by its last bits for as long as it flies.
const SLOWEST_THERE: f64 = 1e-3;
/// The angle of attack at which the wing lifts nothing, radians: with the flaps up, and how much lower
/// with them full. Fitted to level flight.
const NO_LIFT: f64 = -3.46 * DEG;
const NO_LIFT_FLAPS: f64 = 8.25 * DEG;
/// With its throttle at this SPD has nothing more to give.
const FULL_THROTTLE: f64 = 1.0;
/// For each radian that the wing is past its limit it adds this much of the throttle's travel, 0.2 a degree, so
/// that it has nothing more to give soon. Stronger, gusts alone open the throttle to its stop
/// (docs/design/m8-autopilot-earlier-guard.md).
const ADDED: f64 = 0.2 / DEG;
/// How long the angle past the limit is smoothed over for that, seconds.
const PAST_FOLLOWS_S: f64 = 1.0;
/// The most of it that's taken back a second.
const TAKEN_BACK: f64 = 0.1;
/// With none to give, the pitch comes down by as much as the wing is past its limit, and by as much again over this
/// long, seconds.
const CEILING_FOLLOWS_S: f64 = 4.0;
/// With power in hand again it may go up by this much a second or more, radians. The law doesn't get here any
/// more: while the ceiling holds, [`Added`] keeps the throttle at its stop. Only the law without it does, behind
/// the tests' switch.
const CEILING_LIFTS: f64 = 0.5 * DEG;
/// The bank asked for by each degree of heading while the guard is at work. The nose swings as the wings
/// rock, and the whole gain takes that for a turn and feeds it: at the first flap stop up to 30 degrees of
/// bank (docs/design/m8-autopilot-flaps-swing-cause.md).
const CALM_HEADING_GAIN: f64 = 0.7;
/// How long it takes to go from the one gain to the other, seconds.
const CALM_AFTER_S: f64 = 2.0;
/// With SPD off the guard is at work from this far under the limit, radians: the wing settles there.
const AT_WORK: f64 = 0.5 * DEG;
/// The angle of attack at which the wing at `s` lifts nothing, and how far over that it is now.
fn lifting(s: &SensorFrame) -> (f64, f64) {
    let none = NO_LIFT - NO_LIFT_FLAPS * s.flaps;
    (none, max(0.0, s.alpha - none))
}
/// How far the wing at `s` is past the angle that [`Law::SlowestSpeed`] keeps it to, radians: the one it
/// would have at [`SLOWEST_HELD`] with the load it carries, or [`HIGHEST_ALPHA`] if that's less.
pub fn past(s: &SensorFrame) -> f64 {
    let (none, lift) = lifting(s);
    let share = s.ias / SLOWEST_HELD;
    s.alpha - min(HIGHEST_ALPHA, none + lift * share * share)
}
/// Whether [`Law::SlowestSpeed`], holding the airspeed at `s` with this `throttle`, has no power left and
/// the wing at its limit or within half a degree of it: a climb is given up for the airspeed there.
pub fn out_of_power(s: &SensorFrame, throttle: f64) -> bool {
    throttle >= FULL_THROTTLE && past(s) > -AT_WORK
}
/// The slowest airspeed that [`Law::SlowestSpeed`] aims for: [`SLOWEST_HELD`], or if that's faster the one
/// at which the wing would carry the load of the moment at [`HIGHEST_ALPHA`], smoothed.
#[derive(Debug, Clone, Copy, Default)]
pub struct Slowest(Option<f64>);
impl Slowest {
    /// The airspeed aimed for at `s`, m/s, `dt` seconds after the last look, with `chosen` on the panel.
    pub fn aimed(&mut self, chosen: f64, s: &SensorFrame, dt: f64) -> f64 {
        let (none, lift) = lifting(s);
        let now = max(SLOWEST_HELD, s.ias * (lift / (HIGHEST_ALPHA - none)).sqrt());
        let smoothed = match self.0 {
            None => now,
            Some(last) if fdlibm::fabs(now - last) < SLOWEST_THERE => now,
            Some(last) => last + (now - last) * min(1.0, dt / SLOWEST_FOLLOWS_S),
        };
        self.0 = Some(smoothed);
        max(chosen, min(smoothed, MOST_ADDED))
    }
}
/// The highest pitch that [`Law::SlowestSpeed`] may ask for while the wing is past its limit and the throttle
/// has no more to give, radians: at its stop with SPD on, or in the pilot's hand. It starts at the pitch of the
/// moment, so that nothing jumps, and is gone once the pitch that the climb takes is under it.
#[derive(Debug, Clone, Copy, Default)]
struct Ceiling(Option<f64>);
impl Ceiling {
    /// The highest pitch for this tick of `dt` seconds, where the climb takes `aimed` and the wing is `past`
    /// its limit, radians. `spent` says that the throttle has no more to give.
    fn over(&mut self, aimed: f64, past: f64, spent: bool, dt: f64) -> f64 {
        let aimed = min(aimed, HIGHEST_PITCH);
        let holds = spent && past > 0.0;
        let Some(last) = self.0.or(holds.then_some(aimed + past)) else { return HIGHEST_PITCH };
        let rate = -past / CEILING_FOLLOWS_S;
        let now = last + dt * if spent { rate } else { max(rate, CEILING_LIFTS) };
        let most = now - past;
        self.0 = if most < aimed { Some(now) } else { holds.then_some(aimed + past) };
        clamp(most, LOWEST_PITCH, HIGHEST_PITCH)
    }
}
/// The throttle that [`Law::SlowestSpeed`] adds to what holds the airspeed, while the wing is past its limit: all
/// there is while the [`Ceiling`] holds the nose down, or the two would take turns.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Added {
    /// How far the wing is past its limit, smoothed, radians.
    past: f64,
    throttle: f64,
}
impl Added {
    /// The throttle for this tick of `dt` seconds, where holding the airspeed takes `throttle` and there's `full`
    /// of it. `holds` says that the ceiling does.
    pub(crate) fn onto(&mut self, throttle: f64, full: f64, past: f64, holds: bool, dt: f64) -> f64 {
        #[cfg(not(test))]
        let strength = ADDED;
        #[cfg(test)]
        let strength = ADDED_OVER.get().unwrap_or(ADDED);
        #[cfg(test)]
        if strength == 0.0 {
            return throttle;
        }
        self.past = max(0.0, self.past + (past - self.past) * min(1.0, dt / PAST_FOLLOWS_S));
        let room = full - throttle;
        let asked = if holds { room } else { self.past * strength };
        let added = max(asked, self.throttle - TAKEN_BACK * dt);
        self.throttle = clamp(added, 0.0, room);
        // All of it to the last bit, as the ceiling goes by the stop.
        if added >= room { full } else { throttle + self.throttle }
    }
}
#[cfg(test)]
thread_local! {
    /// Test-only: how much a radian adds in place of [`ADDED`]. With 0 it's the law without [`Added`].
    pub(crate) static ADDED_OVER: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    /// Test-only: the most throttle there is in place of all of it, to fly with no power left.
    pub(crate) static MOST_THROTTLE: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    /// Test-only: the pitch that the last tick asked for, how far the wing was past the third law's limit in
    /// it, radians, and the airspeed, m/s.
    pub(crate) static ASKED: std::cell::Cell<[f64; 3]> = const { std::cell::Cell::new([0.0; 3]) };
}
#[derive(Debug, Clone)]
pub struct Autopilot {
    law: Law,
    roll: PID,
    pitch: PID,
    speed: PID,
    active: bool,
    reference: Option<Controls>,
    /// The wing's angle the pitch is aimed by: the angle of attack at switch-on, and on the later laws
    /// what it has followed to since.
    alpha: f64,
    /// While [`Law::SlowestSpeed`] holds the airspeed.
    slowest: Slowest,
    added: Added,
    /// While it holds an altitude, a climb or a slope.
    ceiling: Ceiling,
    /// How far the heading's gain has gone to [`CALM_HEADING_GAIN`], from 0 to 1.
    calm: f64,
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
            slowest: Slowest::default(),
            added: Added::default(),
            ceiling: Ceiling::default(),
            calm: 0.0,
        }
    }
}
impl Autopilot {
    pub fn new() -> Self {
        Self::default()
    }
    /// Test-only: how far the heading's gain has gone to the calm one, from 0 to 1.
    #[cfg(test)]
    pub(crate) fn calm(&self) -> f64 {
        self.calm
    }
    /// Test-only: the throttle added for the wing past its limit, and whether the ceiling holds the nose down.
    #[cfg(test)]
    pub(crate) fn guard(&self) -> (f64, bool) {
        (self.added.throttle, self.ceiling.0.is_some())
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
        self.slowest = Slowest::default();
        self.added = Added::default();
        self.ceiling = Ceiling::default();
        self.calm = 0.0;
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
        if command.guide.is_some() && !self.law.follows() {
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
            self.slowest = Slowest::default();
            self.added = Added::default();
            self.ceiling = Ceiling::default();
            self.calm = 0.0;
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
        let newest = self.law == Law::SlowestSpeed;
        let at_work =
            newest && if command.throttle_hold { self.ceiling.0.is_some() } else { past(s) > -AT_WORK };
        self.calm = clamp(self.calm + if at_work { dt } else { -dt } / CALM_AFTER_S, 0.0, 1.0);
        if command.heading_hold || followed.is_some() {
            let bank = match followed {
                Some(followed) => followed.bank,
                None => {
                    let whole = heading_gain(strips, s.ias);
                    let gain = whole + (min(whole, CALM_HEADING_GAIN) - whole) * self.calm;
                    clamp(wrap_pi((command.heading - s.heading) * DEG) * gain, -25.0 * DEG, 25.0 * DEG)
                }
            };
            let roll = self.roll.update_with_gain(bank_gain(strips), bank - s.roll, dt, 0.0);
            output.aileron = clamp(reference.aileron + roll, -1.0, 1.0);
            output.rudder = clamp(reference.rudder + 2.5 * s.beta - 0.6 * s.yaw_rate, -1.0, 1.0);
        }
        let kept_fast = newest && command.throttle_hold;
        let airspeed = if kept_fast {
            self.slowest.aimed(command.airspeed, s, dt)
        } else {
            self.slowest = Slowest::default();
            self.added = Added::default();
            command.airspeed
        };
        let full = FULL_THROTTLE;
        #[cfg(test)]
        let full = MOST_THROTTLE.with(std::cell::Cell::get).unwrap_or(full);
        if command.throttle_hold {
            let throttle = self.speed.update_with_feed_forward(airspeed - s.ias, dt, reference.throttle);
            output.throttle = min(throttle, full);
            if newest {
                let holds = self.ceiling.0.is_some();
                output.throttle = self.added.onto(output.throttle, full, past(s), holds, dt);
            }
        }
        let slope = followed.and_then(|followed| followed.climb);
        let vertical = command.vertical_mode != VerticalMode::Off || slope.is_some();
        let ceiled = newest && vertical;
        if !ceiled {
            self.ceiling = Ceiling::default();
        }
        if vertical {
            let mut target_vs = if let Some(climb) = slope {
                climb
            } else if command.vertical_mode == VerticalMode::Altitude {
                clamp((command.altitude - s.altitude_indicated) * 0.045, -4.0, 4.0)
            } else {
                clamp(command.vertical_speed, -5.0, 5.0)
            };
            if command.throttle_hold && target_vs > 0.0 {
                target_vs = clamp(target_vs + 0.6 * min(0.0, s.ias - airspeed), -2.0, target_vs);
            }
            let guarded = self.law.follows() && !command.throttle_hold;
            let room = if newest { -past(s) } else { HIGHEST_ALPHA - s.alpha };
            if guarded && target_vs > 0.0 {
                target_vs *= clamp(room / CLIMB_FADES, 0.0, 1.0);
            }
            let climb = fdlibm::atan2(target_vs, max(SLOWEST_TAS, s.tas));
            let aimed = climb + self.alpha;
            let highest_pitch = if ceiled {
                self.ceiling.over(aimed, past(s), guarded || output.throttle >= full, dt)
            } else {
                HIGHEST_PITCH
            };
            let target_pitch = clamp(aimed, LOWEST_PITCH, highest_pitch);
            #[cfg(test)]
            ASKED.set([target_pitch, past(s), s.ias]);
            let pitch = self.pitch.update(target_pitch - s.pitch, dt);
            let elevator = reference.elevator + pitch;
            output.elevator = clamp(elevator, -1.0, 1.0);
            if self.law.follows() {
                let short = climb - fdlibm::atan2(s.vertical_speed, max(SLOWEST_TAS, s.tas));
                let short = if guarded { min(short, room) } else { short };
                // Against a limit it only comes back.
                let highest = aimed >= highest_pitch || pitch >= self.pitch.limit || elevator >= 1.0;
                let lowest = aimed <= LOWEST_PITCH || pitch <= self.pitch.minimum || elevator <= -1.0;
                if !(short > 0.0 && highest || short < 0.0 && lowest) {
                    self.alpha =
                        clamp(self.alpha + short * dt / angle_follows(), LOWEST_PITCH, HIGHEST_PITCH);
                }
            }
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
        /// The airspeed, kt, and how far the flaps are out.
        kt: f64,
        flaps: f64,
    }

    /// Level flight asked of the second law, with the throttle left alone, well under 7° of angle of attack.
    const LEVEL: Flown = Flown {
        law: Law::FollowedAngle,
        angle_of_attack: 3.0,
        asked: 0.0,
        speed_held: false,
        stuck_at: None,
        elevator: 0.0,
        kt: 89.0,
        flaps: 0.0,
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
            (s.ias, s.flaps) = (self.kt * KNOT, self.flaps);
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

    /// The third law's guard is the same one, but it keeps to the angle that the wing would have at 60 kt, or
    /// to 10° if that's less.
    #[test]
    fn the_third_law_guards_the_angle_at_60_kt_with_the_airspeed_not_held() {
        let third = Flown { law: Law::SlowestSpeed, ..LEVEL };
        // Full flaps at 57 kt and 3°: the wing lifts from -11.71°, so at 60 kt it would have 1.57°.
        let slow = Flown { angle_of_attack: 3.0, kt: 57.0, flaps: 1.0, ..third };
        let past = 14.71 * (1.0 - 0.95 * 0.95);
        // Sinking there, the kept angle comes down by a 5 s part of that each second, and stops at the limit.
        let [nose] = slow.after([-0.5]);
        assert!((nose + 10.0).abs() < 0.01, "{nose}");
        let [second] = Flown { law: Law::FollowedAngle, ..slow }.after([-0.5]);
        assert!(second > 3.0, "{second}");
        // Half the fade under its limit, half of the climb is all that it asks for, and all of a descent.
        let kt = 60.0 * ((14.71 + 1.5) / 14.71_f64).sqrt();
        let half = Flown { asked: 2.5, kt, ..slow };
        let [nose] = half.after([1.25]);
        assert!((nose - 3.0).abs() < 0.01, "{nose}");
        let [nose] = Flown { asked: -2.5, ..half }.after([-2.5]);
        assert!((nose - 3.0).abs() < 0.01, "{nose}");
        // Fast enough for the 10° to be the less, it's the second law to the bit, flaps in or out.
        for flaps in [0.0, 1.0] {
            for angle_of_attack in [8.5, 11.0] {
                let fast = Flown { angle_of_attack, asked: 2.5, flaps, kt: 80.0, ..third };
                let climbs = [1.0, -1.0, 2.0];
                let second = Flown { law: Law::FollowedAngle, ..fast }.after(climbs);
                assert_eq!(fast.after(climbs).map(f64::to_bits), second.map(f64::to_bits));
            }
        }
        assert!(past > 1.4);
    }

    /// The bank asked for by the heading goes to half over two seconds while the guard is at work, and back.
    #[test]
    fn the_heading_s_gain_is_halved_only_while_the_third_law_s_guard_is_at_work() {
        let fast = reading();
        // 57 kt with full flaps, some 1.4° past the limit, and inside it at 62 kt.
        let slow = SensorFrame { ias: 57.0 * KNOT, alpha: 3.0 * DEG, flaps: 1.0, ..fast };
        let near = SensorFrame { ias: 60.5 * KNOT, ..slow };
        let inside = SensorFrame { ias: 62.0 * KNOT, ..slow };
        assert!(past(&near) < 0.0 && past(&near) > -AT_WORK && past(&inside) < -AT_WORK);
        let mut command = AutopilotCommand { enabled: true, heading_hold: true, ..Default::default() };
        (command.vertical_mode, command.altitude) = (VerticalMode::Altitude, slow.altitude_indicated);
        (command.heading, command.airspeed) = (slow.heading + 2.0, 65.0 * KNOT);
        let input = Controls { throttle: 0.5, ..Default::default() };
        let start = |law: Law| {
            let mut ap = Autopilot::new();
            ap.set_law(law);
            ap
        };
        let fly = |ap: &mut Autopilot, command: &AutopilotCommand, s: &SensorFrame, seconds: f64| {
            let ticks = (seconds / DT).round() as usize;
            let fly = |_| ap.update(&mut { *command }, &input, s, DT).unwrap().aileron;
            let aileron = (0..ticks).map(fly).last().unwrap();
            (aileron, ap.calm)
        };
        for at in [&slow, &near] {
            let mut ap = start(Law::SlowestSpeed);
            assert!((fly(&mut ap, &command, at, 1.0).1 - 0.5).abs() < 0.01);
            assert!((fly(&mut ap, &command, at, 4.0).1 - 1.0).abs() < 1e-12);
            assert!((fly(&mut ap, &command, &inside, 1.0).1 - 0.5).abs() < 0.01);
            assert!(fly(&mut ap, &command, &inside, 2.0).1 == 0.0);
        }
        // The first tick asks for what the second law does, and later for half of it.
        let [mut second, mut third] = [start(Law::FollowedAngle), start(Law::SlowestSpeed)];
        let first = fly(&mut third, &command, &slow, DT).0 / fly(&mut second, &command, &slow, DT).0;
        assert!((first - 1.0).abs() < 0.01, "{first}");
        fly(&mut third, &command, &slow, 3.0);
        fly(&mut second, &command, &slow, 3.0);
        let later = |ap: &mut Autopilot| {
            ap.roll.reset();
            fly(ap, &command, &slow, DT).0
        };
        let share = later(&mut third) / later(&mut second);
        assert!((share - 0.5).abs() < 1e-9 && second.calm == 0.0, "{share}");
        // It's gone with the autopilot, and never there with the airspeed held and power in hand.
        let mut off = third.clone();
        fly(&mut off, &AutopilotCommand { enabled: false, ..command }, &slow, DT);
        assert!(third.calm == 1.0 && off.calm == 0.0);
        let held = AutopilotCommand { throttle_hold: true, airspeed: slow.ias, ..command };
        let fly_from = |throttle: f64| {
            let mut ap = start(Law::SlowestSpeed);
            let input = Controls { throttle, ..Default::default() };
            let ticks = (3.0 / DT).round() as usize;
            let most = (0..ticks)
                .map(|_| ap.update(&mut { held }, &input, &slow, DT).unwrap().throttle)
                .fold(0.0, f64::max);
            (most, ap.calm)
        };
        let (most, calm) = fly_from(0.3);
        assert!(most > 0.5 && most < 1.0 && calm == 0.0, "{most} {calm}");
        let (most, calm) = fly_from(0.9);
        assert!(most == 1.0 && calm > 0.5, "{most} {calm}");
    }

    /// Straight and level at 36 m/s and 5° of angle of attack, by a snapshot of a flight.
    fn reading() -> SensorFrame {
        let a = trainer();
        let at = InitialCondition { altitude_msl: 1_000.0, airspeed: 46.0, ..Default::default() };
        let env = EnvironmentSnapshot {
            terrain: std::sync::Arc::new(AnalyticTerrain::new(at.lat, at.lon, 0.0)),
            weather: Weather::default(),
            utc: 0.0,
            turbulence_seed: 172,
        };
        let state = create_state(&a, &env, &at, 0.0).unwrap();
        let s = read_sensors(&state, &Controls::default(), &env, &a).unwrap();
        SensorFrame { ias: 36.0, alpha: 5.0 * DEG, flaps: 0.0, ..s }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn spd_aims_for_the_fastest_of_the_speed_chosen_60_kt_and_the_one_at_10_degrees() {
        let s = reading();
        let first = |chosen: f64, s: &SensorFrame| Slowest::default().aimed(chosen, s, DT);
        // The speed at 10° is under 60 kt here, and with the flaps out at 34 m/s.
        assert!(close(first(20.0, &s), 60.0 * KNOT) && close(first(35.0, &s), 35.0));
        assert!(close(first(20.0, &SensorFrame { ias: 34.0, flaps: 1.0, ..s }), 60.0 * KNOT));
        // At 10° it's the speed there is, whatever the flaps; past it more, by the square root of the lift.
        let at_ten = SensorFrame { ias: 33.0, alpha: 10.0 * DEG, ..s };
        assert!(close(first(20.0, &at_ten), 33.0));
        assert!(close(first(20.0, &SensorFrame { flaps: 1.0, ..at_ten }), 33.0));
        let past_ten = SensorFrame { ias: 31.0, alpha: 12.0 * DEG, ..s };
        assert!(close(first(20.0, &past_ten), 31.0 * (15.46_f64 / 13.46).sqrt()));
        // A gust or a wrong reading adds no more than 68 kt, and a faster choice stands.
        let wild = SensorFrame { ias: 60.0, alpha: 30.0 * DEG, ..s };
        assert!(close(first(20.0, &wild), 68.0 * KNOT) && close(first(50.0, &wild), 50.0));
        // Pushed down, the wing lifts nothing: 60 kt, and no climb gives way.
        let pushed = SensorFrame { ias: 50.0, alpha: -12.0 * DEG, ..s };
        assert!(close(first(20.0, &pushed), 60.0 * KNOT) && past(&pushed) < 0.0);
        // It gets there over 2 s, and back to 60 kt to the last bit.
        let mut aims = Slowest::default();
        aims.aimed(20.0, &s, DT);
        let after = (0..240).map(|_| aims.aimed(20.0, &at_ten, DT)).last().unwrap();
        let share = (after - 60.0 * KNOT) / (33.0 - 60.0 * KNOT);
        assert!((share - 0.632).abs() < 0.002, "{share}");
        let back = (0..30 * 120).map(|_| aims.aimed(20.0, &s, DT)).last().unwrap();
        assert_eq!(back, 60.0 * KNOT);
    }

    #[test]
    fn the_wing_is_past_its_limit_under_60_kt_and_over_10_degrees() {
        let s = reading();
        let at = |ias: f64, alpha: f64, flaps: f64| {
            past(&SensorFrame { ias: ias * KNOT, alpha: alpha * DEG, flaps, ..s }) / DEG
        };
        assert!(at(60.1, 9.9, 0.0) < 0.0 && at(60.1, 9.9, 1.0) < 0.0 && at(75.0, -2.0, 1.0) < 0.0);
        assert!(close(at(70.0, 11.0, 0.0), 1.0) && close(at(70.0, 11.0, 1.0), 1.0));
        assert!(close(at(57.0, 3.0, 1.0), 14.71 * (1.0 - 0.95 * 0.95)));
        let out = |ias: f64, throttle: f64| {
            out_of_power(&SensorFrame { ias: ias * KNOT, alpha: 3.0 * DEG, flaps: 1.0, ..s }, throttle)
        };
        assert!(out(57.0, 1.0) && out(60.5, 1.0) && !out(65.0, 1.0) && !out(57.0, 0.99));
    }

    #[test]
    fn throttle_is_added_for_the_wing_past_its_limit_and_all_of_it_while_the_ceiling_holds() {
        let fly = |added: &mut Added, throttle: f64, past: f64, holds: bool, seconds: f64| {
            let ticks = (seconds / DT).round() as usize;
            (0..ticks).map(|_| added.onto(throttle, 1.0, past * DEG, holds, DT)).last().unwrap()
        };
        // Inside its limit it's SPD's own to the bit, with none left too.
        for throttle in [0.0, 0.123_456_789, 1.0] {
            assert_eq!(fly(&mut Added::default(), throttle, -1.0, false, 3.0).to_bits(), throttle.to_bits());
        }
        // 2 degrees past it's 0.4 more, over a second, and as soon after some seconds well inside it.
        let mut added = Added::default();
        fly(&mut added, 0.3, -5.0, false, 4.0);
        assert!((fly(&mut added, 0.3, 2.0, false, 1.0) - (0.3 + 0.4 * 0.632)).abs() < 0.002);
        assert!((fly(&mut added, 0.3, 2.0, false, 9.0) - 0.7).abs() < 0.001);
        // Back inside it's taken back by a tenth a second, and none of it stays.
        assert!((fly(&mut added, 0.3, -5.0, false, 1.0) - 0.6).abs() < 0.002);
        assert!((fly(&mut added, 0.3, -5.0, false, 2.0) - 0.4).abs() < 0.002);
        assert_eq!(fly(&mut added, 0.3, -5.0, false, 2.0), 0.3);
        // While the ceiling holds it's all there is, to the last bit, and afterwards it goes as slowly.
        assert_eq!(fly(&mut added, 0.3, 0.0, true, DT), 1.0);
        assert_eq!(fly(&mut added, 0.123_456_789, 0.0, true, 3.0), 1.0);
        assert!((fly(&mut added, 0.3, -5.0, false, 1.0) - 0.9).abs() < 0.002);
        // What's added is never more than there's room for, so it starts back from the stop.
        fly(&mut added, 0.9, 9.0, false, 5.0);
        assert!((fly(&mut added, 0.9, -20.0, false, DT) - 1.0).abs() < 0.002);
    }

    #[test]
    fn the_ceiling_comes_down_from_the_pitch_of_the_moment_and_lifts_with_power_in_hand() {
        let over = |ceiling: &mut Ceiling, past: f64, spent: bool, seconds: f64| {
            let ticks = (seconds / DT).round() as usize;
            (0..ticks).map(|_| ceiling.over(8.0 * DEG, past * DEG, spent, DT) / DEG).last().unwrap()
        };
        // Neither past the limit nor out of power, or only one of them: the pitch's own limit.
        for (past, spent) in [(-1.0, false), (-1.0, true), (2.0, false)] {
            let mut ceiling = Ceiling::default();
            assert!(close(over(&mut ceiling, past, spent, 1.0), 15.0) && ceiling.0.is_none());
        }
        let mut ceiling = Ceiling::default();
        assert!((over(&mut ceiling, 1.0, true, DT) - 8.0).abs() < 0.01);
        // 1 degree past for 8 s takes it down 2 degrees, and back at the limit it's lifted by that 1.
        assert!((over(&mut ceiling, 1.0, true, 8.0 - DT) - 6.0).abs() < 0.01);
        assert!((over(&mut ceiling, 0.0, true, 10.0) - 7.0).abs() < 0.01);
        // With power in hand it lifts by half a degree a second, and is gone over the pitch of the climb.
        assert!((over(&mut ceiling, 0.0, false, 1.0) - 7.5).abs() < 0.01);
        over(&mut ceiling, 0.0, false, 2.0);
        assert!(ceiling.0.is_none());
    }

    /// What the third law does with the pitch and the bank, against the second at the same readings.
    #[test]
    fn a_climb_gives_way_to_60_kt_and_the_heading_s_gain_is_calmer_only_under_the_ceiling() {
        let slow = SensorFrame { ias: 28.0, alpha: 6.0 * DEG, ..reading() };
        let mut command =
            AutopilotCommand { enabled: true, throttle_hold: true, airspeed: 25.0, ..Default::default() };
        (command.vertical_mode, command.vertical_speed) = (VerticalMode::VerticalSpeed, 3.0);
        (command.heading_hold, command.heading) = (true, slow.heading + 2.0);
        // The bank goes by the ceiling of the tick before.
        let fly = |law: Law, s: &SensorFrame, most: Option<f64>| {
            let mut ap = Autopilot::new();
            ap.set_law(law);
            MOST_THROTTLE.set(most);
            let input = Controls { throttle: 0.5, ..Default::default() };
            let out = [0, 1].map(|_| ap.update(&mut { command }, &input, s, DT).unwrap());
            MOST_THROTTLE.set(None);
            (out[1], ap)
        };
        // 25 m/s is chosen and it flies at 28, so the second law climbs. The third wants 60 kt first.
        let ((second, _), (third, with_power)) =
            (fly(Law::FollowedAngle, &slow, None), fly(Law::SlowestSpeed, &slow, None));
        assert!(third.elevator < second.elevator - 0.01, "{} and {}", third.elevator, second.elevator);
        // With power in hand its bank is the second's.
        assert!(with_power.ceiling.0.is_none() && second.aileron > 0.01);
        assert_eq!(third.aileron, second.aileron);
        // With none left and the wing past its limit it's calmer, and the kept angle doesn't grow.
        let mut past_it = SensorFrame { alpha: 11.0 * DEG, vertical_speed: -2.0, ..slow };
        let ((second, _), (third, mut spent)) =
            (fly(Law::FollowedAngle, &past_it, Some(0.0)), fly(Law::SlowestSpeed, &past_it, Some(0.0)));
        assert!(spent.ceiling.0.is_some() && close(spent.calm, DT / CALM_AFTER_S));
        assert!(third.aileron < second.aileron);
        let kept = spent.alpha;
        MOST_THROTTLE.set(Some(0.0));
        for _ in 0..120 {
            // The nose is where it's asked to be, so that it's the ceiling that holds the angle and nothing else.
            past_it.pitch = ASKED.get()[0];
            spent.update(&mut { command }, &Controls::default(), &past_it, DT).unwrap();
        }
        MOST_THROTTLE.set(None);
        assert!(spent.alpha <= kept, "{} from {}", spent.alpha / DEG, kept / DEG);
        // Inside its limit there's no ceiling, whatever the throttle.
        let inside = SensorFrame { ias: 33.0, alpha: 8.5 * DEG, ..slow };
        assert!(past(&inside) < -DEG && fly(Law::SlowestSpeed, &inside, Some(0.0)).1.ceiling.0.is_none());
    }

    /// With SPD off the throttle is the pilot's, so past the limit the nose comes down whatever it is.
    #[test]
    fn with_the_airspeed_not_held_the_ceiling_holds_past_the_limit_at_any_throttle() {
        let slow = SensorFrame { ias: 28.0, alpha: 11.0 * DEG, ..reading() };
        let mut command = AutopilotCommand { enabled: true, ..Default::default() };
        (command.vertical_mode, command.vertical_speed) = (VerticalMode::VerticalSpeed, 3.0);
        let fly = |law: Law, s: &SensorFrame, throttle: f64| {
            let mut ap = Autopilot::new();
            ap.set_law(law);
            let input = Controls { throttle, ..Default::default() };
            for _ in 0..240 {
                ap.update(&mut { command }, &input, s, DT).unwrap();
            }
            (ASKED.get()[0] / DEG, ap.ceiling.0.is_some())
        };
        for throttle in [0.0, 0.5, 1.0] {
            let (third, holds) = fly(Law::SlowestSpeed, &slow, throttle);
            // From the pitch of the first moment, 11°, it comes down by a quarter of what it's past each second.
            let past = past(&slow) / DEG;
            assert!(holds && (third - (11.0 - 0.5 * past)).abs() < 0.02, "{third} {past}");
            assert!(!fly(Law::FollowedAngle, &slow, throttle).1);
            let inside = SensorFrame { ias: 33.0, alpha: 8.5 * DEG, ..slow };
            assert!(!fly(Law::SlowestSpeed, &inside, throttle).1);
        }
    }

    /// The throttle added is the third law's with the airspeed held, and starts over with it.
    #[test]
    fn the_throttle_added_is_forgotten_with_the_airspeed_let_go() {
        let slow = SensorFrame { ias: 57.0 * KNOT, alpha: 3.0 * DEG, flaps: 1.0, ..reading() };
        let held =
            AutopilotCommand { enabled: true, throttle_hold: true, airspeed: slow.ias, ..Default::default() };
        let input = Controls { throttle: 0.3, ..Default::default() };
        let fly = |ap: &mut Autopilot, command: AutopilotCommand, s: &SensorFrame, seconds: f64| {
            let ticks = (seconds / DT).round() as usize;
            let fly = |_| ap.update(&mut { command }, &input, s, DT).unwrap().throttle;
            (0..ticks).map(fly).last().unwrap()
        };
        let mut ap = Autopilot::new();
        ap.set_law(Law::SlowestSpeed);
        fly(&mut ap, held, &slow, 3.0);
        assert!(ap.added.past > DEG && ap.added.throttle > 0.2);
        for off in
            [AutopilotCommand { throttle_hold: false, ..held }, AutopilotCommand { enabled: false, ..held }]
        {
            let mut ap = ap.clone();
            fly(&mut ap, off, &slow, DT);
            assert!(ap.added.past == 0.0 && ap.added.throttle == 0.0);
            // And held again it adds as from the start, to the bit.
            let mut fresh = Autopilot::new();
            fresh.set_law(Law::SlowestSpeed);
            let [again, first] = [&mut ap, &mut fresh].map(|ap| {
                fly(ap, held, &slow, 1.0);
                [ap.added.past, ap.added.throttle].map(f64::to_bits)
            });
            assert_eq!(again, first);
        }
        // With the airspeed not held the throttle is the pilot's, however far past its limit the wing is.
        let by_hand = AutopilotCommand { throttle_hold: false, ..held };
        assert_eq!(fly(&mut ap, by_hand, &slow, 3.0), 0.3);
        // The second law adds none.
        ap.set_law(Law::FollowedAngle);
        fly(&mut ap, held, &slow, 3.0);
        assert!(ap.added.past == 0.0 && ap.added.throttle == 0.0);
    }

    /// Switched off and on, or with SPD off for a moment, it starts over from what it reads then.
    #[test]
    fn the_speed_aimed_for_and_the_ceiling_are_forgotten_with_the_airspeed_let_go() {
        let s = reading();
        let fast = SensorFrame { ias: 33.0, alpha: 11.0 * DEG, ..s };
        let input = Controls { throttle: 0.5, ..Default::default() };
        let mut command =
            AutopilotCommand { enabled: true, throttle_hold: true, airspeed: 25.0, ..Default::default() };
        command.vertical_mode = VerticalMode::VerticalSpeed;
        let mut ap = Autopilot::new();
        ap.set_law(Law::SlowestSpeed);
        // Any throttle is all there is, so the ceiling holds too.
        MOST_THROTTLE.set(Some(0.0));
        ap.update(&mut command, &input, &fast, DT).unwrap();
        assert!(ap.slowest.0.is_some_and(|slowest| slowest > 33.0) && ap.ceiling.0.is_some());
        let level_off = AutopilotCommand { vertical_mode: VerticalMode::Off, ..command };
        let mut other = ap.clone();
        other.update(&mut { level_off }, &input, &fast, DT).unwrap();
        assert!(other.slowest.0.is_some() && other.ceiling.0.is_none());
        for off in [
            AutopilotCommand { throttle_hold: false, ..command },
            AutopilotCommand { enabled: false, ..command },
        ] {
            let mut ap = ap.clone();
            ap.update(&mut { off }, &input, &s, DT).unwrap();
            assert!(ap.slowest.0.is_none() && ap.ceiling.0.is_none());
            ap.update(&mut { command }, &input, &s, DT).unwrap();
            assert!(ap.slowest.0.is_some_and(|slowest| close(slowest, 60.0 * KNOT)));
            assert!(ap.ceiling.0.is_none());
        }
        MOST_THROTTLE.set(None);
        // The second law keeps none.
        ap.set_law(Law::FollowedAngle);
        ap.update(&mut { command }, &input, &fast, DT).unwrap();
        assert!(ap.slowest.0.is_none() && ap.ceiling.0.is_none());
    }
}
