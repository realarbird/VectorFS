//! Autopilot acts through the same control surfaces and engine as manual input.
use crate::{error::SimError, types::*};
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
#[cfg(test)]
thread_local! {
    /// Test-only: the gain in place of the aircraft's, to compare the two on the strips.
    pub(crate) static BANK_GAIN_OVER: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
/// `a`'s own gain, read at each use and kept nowhere, so that no reset, replay or change of the
/// aircraft can leave another's behind.
fn bank_gain(a: &AircraftDefinition) -> f64 {
    #[cfg(test)]
    if let Some(gain) = BANK_GAIN_OVER.with(std::cell::Cell::get) {
        return gain;
    }
    if a.flight_model.as_ref().is_some_and(|m| m.strips.is_some()) { STRIPS_BANK_GAIN } else { BANK_GAIN }
}
#[derive(Debug, Clone)]
pub struct Autopilot {
    roll: PID,
    pitch: PID,
    speed: PID,
    active: bool,
    reference: Option<Controls>,
    alpha: f64,
}
impl Default for Autopilot {
    fn default() -> Self {
        Self {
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
    pub fn reset(&mut self) {
        self.roll.reset();
        self.pitch.reset();
        self.speed.reset();
        self.active = false;
        self.reference = None;
    }
    /// The controls at `s`, always with the bank gain of an aircraft without the strips, whatever is
    /// flown: it isn't told which. The engine calls `update_on`, which reads the gain from the aircraft.
    pub fn update(
        &mut self,
        command: &mut AutopilotCommand,
        input: &Controls,
        s: &SensorFrame,
        dt: f64,
    ) -> Result<Controls, SimError> {
        self.update_with(BANK_GAIN, command, input, s, dt)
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
        self.update_with(bank_gain(a), command, input, s, dt)
    }
    fn update_with(
        &mut self,
        bank_gain: f64,
        command: &mut AutopilotCommand,
        input: &Controls,
        s: &SensorFrame,
        dt: f64,
    ) -> Result<Controls, SimError> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(SimError::InvalidTimestep);
        }
        if !command.enabled {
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
        {
            command.enabled = false;
            self.reset();
            return Ok(*input);
        }
        let mut output = *input;
        if command.heading_hold {
            let bank = clamp(wrap_pi((command.heading - s.heading) * DEG) * 1.4, -25.0 * DEG, 25.0 * DEG);
            let roll = self.roll.update_with_gain(bank_gain, bank - s.roll, dt, 0.0);
            output.aileron = clamp(reference.aileron + roll, -1.0, 1.0);
            output.rudder = clamp(reference.rudder + 2.5 * s.beta - 0.6 * s.yaw_rate, -1.0, 1.0);
        }
        if command.vertical_mode != VerticalMode::Off {
            let mut target_vs = if command.vertical_mode == VerticalMode::Altitude {
                clamp((command.altitude - s.altitude_indicated) * 0.045, -4.0, 4.0)
            } else {
                clamp(command.vertical_speed, -5.0, 5.0)
            };
            if command.throttle_hold && target_vs > 0.0 {
                target_vs = clamp(target_vs + 0.6 * min(0.0, s.ias - command.airspeed), -2.0, target_vs);
            }
            let target_pitch =
                clamp(fdlibm::atan2(target_vs, max(25.0, s.tas)) + self.alpha, -10.0 * DEG, 15.0 * DEG);
            output.elevator =
                clamp(reference.elevator + self.pitch.update(target_pitch - s.pitch, dt), -1.0, 1.0);
        }
        if command.throttle_hold {
            output.throttle =
                self.speed.update_with_feed_forward(command.airspeed - s.ias, dt, reference.throttle);
        }
        Ok(output)
    }
}
