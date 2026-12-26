//! The M7 gates' scripted pilot (docs/design/m7-adapter-step6.md, G), moved unchanged out of
//! the taxi gates' and the replay gate's test modules so the `m7_tick_cost` example can fly it:
//! the power settings, the pose a pilot reads, the take-off and landing pilot, and the replay
//! gate's taxi and circuit scripts. Compiled for tests, and with the `m7-harness` feature.
use crate::dynamics::PHYSICS_DT;
use vfs_core::{
    geodesy::{from_ecef, ned_basis},
    math::{DEG, Vec3, dot, hypot, rotate},
    types::{Controls, EnvironmentSnapshot, SimulationState, neutral_controls},
};

/// The systems-less trainer has no idle stop: with the throttle closed its engine makes no
/// torque and stops. A tenth of full throttle idles it at about 690 rpm.
pub const IDLE: f64 = 0.1;
/// About 1 810 rpm, a run-up.
pub const RUN_UP: f64 = 0.6;
/// 2 344 rpm and about 1 690 N of thrust, as the M7 design's static audit has it.
pub const FULL: f64 = 1.0;

/// The throttle of the straight 5 kt taxi's equilibrium (m7-profile-revision.md).
pub const TAXI: f64 = 0.124;

/// Where a public state is and how it moves over the plane: the CG's height above the
/// surface under it, m; pitch and heading, rad; the climb rate and ground speed, m/s; and the
/// body's pitch and yaw rates, rad/s.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub height: f64,
    pub pitch: f64,
    /// Right wing down positive, rad, and the body's roll rate, rad/s.
    pub roll: f64,
    pub roll_rate: f64,
    pub heading: f64,
    pub climb: f64,
    pub speed: f64,
    pub pitch_rate: f64,
    pub yaw_rate: f64,
    /// The CG, ECEF.
    pub position: Vec3,
}

pub fn pose(s: &SimulationState, env: &EnvironmentSnapshot) -> Pose {
    let at = from_ecef(s.position);
    let [north, east, down] = ned_basis(at.lat, at.lon);
    let forward = rotate(s.attitude, [1.0, 0.0, 0.0]);
    let right = rotate(s.attitude, [0.0, 1.0, 0.0]);
    Pose {
        height: at.altitude - env.terrain.sample(at.lat, at.lon).height_ellipsoid,
        pitch: (-dot(forward, down)).clamp(-1.0, 1.0).asin(),
        roll: dot(right, down).clamp(-1.0, 1.0).asin(),
        roll_rate: s.omega[0],
        heading: dot(forward, east).atan2(dot(forward, north)),
        climb: -dot(s.velocity, down),
        speed: hypot(&s.velocity),
        pitch_rate: s.omega[1],
        yaw_rate: s.omega[2],
        position: s.position,
    }
}

/// A scripted pilot for the take-off and the landing (checks 7 and 8), tuned on the legacy
/// model before either ran through the prototype. Its memory is its own; the aircraft's is
/// the public state's.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pilot {
    pitch_integral: f64,
    speed_integral: f64,
    /// When the landing's wheels reached the ground, s.
    pub touchdown: Option<f64>,
}

impl Pilot {
    /// The acceptance tests' pitch pilot: `target` pitch, rad.
    fn elevator(&mut self, p: &Pose, target: f64, base: f64) -> f64 {
        let error = target - p.pitch;
        self.pitch_integral = (self.pitch_integral + error / 120.0).clamp(-0.5, 0.5);
        (base + 3.0 * error + 1.2 * self.pitch_integral - 1.2 * p.pitch_rate).clamp(-1.0, 1.0)
    }

    /// The acceptance tests' runway heading hold, on heading 0.
    pub(crate) fn rudder(p: &Pose) -> f64 {
        (2.5 * -p.heading - 0.5 * p.yaw_rate).clamp(-1.0, 1.0)
    }

    /// The acceptance tests' wing leveler.
    pub(crate) fn aileron(p: &Pose) -> f64 {
        (-1.2 * p.roll - 0.35 * p.roll_rate).clamp(-1.0, 1.0)
    }

    /// Take-off: 5 s on the brakes at idle, 5 s at full throttle on them, then released;
    /// the elevator neutral until 51 kt, then the pitch pilot holds 8 degrees.
    pub fn take_off(&mut self, p: &Pose, t: f64) -> Controls {
        let mut c = neutral_controls();
        c.throttle = if t < 5.0 { IDLE } else { FULL };
        if t < 10.0 {
            (c.brake_left, c.brake_right) = (1.0, 1.0);
        }
        c.rudder = Self::rudder(p);
        c.aileron = Self::aileron(p);
        if p.speed >= 51.0 * 1852.0 / 3600.0 {
            c.elevator = self.elevator(p, 8.0 * DEG, 0.1);
        }
        c
    }

    /// Landing from level flight with full flaps: the throttle holds 55 kt and the pitch
    /// pilot a 1.5 m/s descent, 0.4 m/s below 5 m, until the CG is within 1.45 m of the
    /// ground; then idle, the pitch held at 4 degrees, and after 2 s full brakes and the
    /// elevator neutral; the heading and wings held throughout.
    pub fn land(&mut self, p: &Pose, t: f64) -> Controls {
        let mut c = neutral_controls();
        c.flaps = 1.0;
        c.rudder = Self::rudder(p);
        c.aileron = Self::aileron(p);
        if self.touchdown.is_none() && p.height <= 1.45 {
            self.touchdown = Some(t);
        }
        match self.touchdown {
            None => {
                let error = 55.0 * 1852.0 / 3600.0 - p.speed;
                self.speed_integral = (self.speed_integral + error / 120.0).clamp(-20.0, 20.0);
                c.throttle = (0.45 + 0.1 * error + 0.02 * self.speed_integral).clamp(0.0, 1.0);
                let descent = if p.height > 5.0 { -1.5 } else { -0.4 };
                let target = (2.0 * DEG + 0.05 * (descent - p.climb)).clamp(-0.15, 0.25);
                c.elevator = self.elevator(p, target, 0.0);
            }
            Some(at) if t < at + 2.0 => {
                c.throttle = 0.0;
                c.elevator = self.elevator(p, 4.0 * DEG, 0.0);
            }
            Some(_) => {
                c.throttle = 0.0;
                (c.brake_left, c.brake_right) = (1.0, 1.0);
            }
        }
        c
    }
}

/// 10 kt, m/s.
pub const TEN_KT: f64 = 10.0 * 1852.0 / 3600.0;

/// The taxi's script (m7-replay-gate.md, "The flights"): parked on full brakes at idle for
/// 3 s, a run-up on them for 5 s, then 10 kt north on the harness's throttle hold; full right
/// pedal from 85 m (on the dirt, past the midline) until the heading reaches 30 degrees; 2 s
/// straight; the left brake at 0.6 until the heading is back to north; straight into the
/// inferred ground; and from 185 m idle and full brakes. 60 s.
#[derive(Clone, Copy, Debug, Default)]
pub struct TaxiScript {
    integral: f64,
    pub phase: u8,
    since: f64,
}

impl TaxiScript {
    pub const SECONDS: f64 = 60.0;

    pub fn controls(&mut self, p: &Pose, north_m: f64, t: f64) -> Controls {
        let mut c = neutral_controls();
        if t < 8.0 {
            c.throttle = if t < 3.0 { IDLE } else { RUN_UP };
            (c.brake_left, c.brake_right) = (1.0, 1.0);
            return c;
        }
        match self.phase {
            0 if north_m >= 85.0 => self.phase = 1,
            1 if p.heading >= 30.0 * DEG => (self.phase, self.since) = (2, t),
            2 if t - self.since >= 2.0 => self.phase = 3,
            3 if p.heading <= 0.0 => self.phase = 4,
            4 if north_m >= 185.0 => self.phase = 5,
            _ => {}
        }
        if self.phase == 5 {
            c.throttle = IDLE;
            (c.brake_left, c.brake_right) = (1.0, 1.0);
            return c;
        }
        let error = TEN_KT - p.speed;
        let throttle = TAXI + 0.4 * error + 0.1 * self.integral;
        c.throttle = throttle.clamp(IDLE, FULL);
        if c.throttle == throttle {
            self.integral += error * PHYSICS_DT;
        }
        match self.phase {
            1 => c.rudder = 1.0,
            3 => c.brake_left = 0.6,
            _ => {}
        }
        c
    }
}

/// The circuit's script: the harness's take-off (check 7's) from rest until the CG is 50 ft
/// above where it started, then its landing (check 8's) until at rest. At most 150 s.
#[derive(Clone, Copy, Debug, Default)]
pub struct CircuitScript {
    start_height: Option<f64>,
    pub climbed: bool,
    take_off: Pilot,
    pub land: Pilot,
}

impl CircuitScript {
    pub const SECONDS: f64 = 150.0;

    pub fn controls(&mut self, p: &Pose, t: f64) -> Controls {
        let start = *self.start_height.get_or_insert(p.height);
        self.climbed |= p.height - start >= 15.24;
        if self.climbed { self.land.land(p, t) } else { self.take_off.take_off(p, t) }
    }

    pub fn done(&self, p: &Pose, t: f64) -> bool {
        t >= Self::SECONDS || self.land.touchdown.is_some_and(|at| t > at + 2.0 && p.speed < 0.3)
    }
}
