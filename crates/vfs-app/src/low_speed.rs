//! The autopilot's LOW SPD sign. With the airspeed not held, the newer altitude hold gives up its climb
//! rather than stall the wing (docs/design/m8-autopilot-guard-sign.md). With it held, SPD flies faster than
//! was chosen for the same reason, or with no power left it gives up a climb for it
//! (docs/design/m8-autopilot-slow-speed-hold.md). Nothing else says so.

use vfs_core::math::{DEG, FOOT, KNOT};
use vfs_core::types::{SimulationSnapshot, VerticalMode};
use vfs_sim::autopilot::{Law, Slowest, out_of_power, past};
use vfs_sim::guide::over_slope;

use crate::course::Mode;

/// With the airspeed not held: the angle of attack from which the second law gives up a tenth of its climb or
/// more, radians. It gives up none at 7° and all of it at 10°. The third does from as far under its own limit
/// (docs/design/m8-autopilot-slow-with-spd-off.md).
const HELD_BACK: f64 = 7.3 * DEG;
const SHORT_OF_LIMIT: f64 = 10.0 * DEG - HELD_BACK;
/// How low it is on ALT before a climb is wanted, metres.
const LOW: f64 = 50.0 * FOOT;
/// How far off its altitude counts, metres.
const OFF: f64 = 200.0 * FOOT;
/// On ALT neither counts while it comes back at this climb or faster, m/s.
const COMES_BACK: f64 = 100.0 * FOOT / 60.0;
/// How long it's held back, or off its altitude, before it's lit, and neither before it's out, seconds.
const HELD_BACK_S: f64 = 2.0;
const OFF_S: f64 = 10.0;
const CLEAR_S: f64 = 2.0;
/// With the airspeed held: how much faster than chosen SPD aims before it's lit, and at most before it's
/// out, m/s. SPD's aim moves by a knot or two in light turbulence, so it takes longer to go out too, seconds.
const FASTER: f64 = 0.5 * KNOT;
const AS_CHOSEN: f64 = 0.2 * KNOT;
const AS_CHOSEN_S: f64 = 10.0;
/// A longer step of the flight's time than this between two looks is another flight, seconds.
const JUMP_S: f64 = 5.0;

/// What the overlay says over APR, by `law`: only the third gives up the slope for the airspeed. The others let
/// go there (docs/design/m8-autopilot-slow-with-spd-off.md, SO10).
pub fn help(mode: Mode, law: Law) -> Option<&'static str> {
    (mode == Mode::Approach && law == Law::SlowestSpeed).then_some(
        "With SPD off, the power is yours. If LOW SPD lights on an approach, add power: the autopilot lowers the \
         nose to keep flying speed and goes below the slope.",
    )
}

/// Whether the sign is lit, and how long what it goes by has been so, in the flight's seconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowSpeed {
    lit: bool,
    held_back: f64,
    off: f64,
    clear: f64,
    /// Whether the airspeed was held at the last look, and what SPD aims for then.
    speed_held: bool,
    slowest: Slowest,
    /// The flight's time at the last look.
    seen: f64,
}

/// Whether a climb is wanted.
fn climbing(snapshot: &SimulationSnapshot) -> bool {
    let (ap, s) = (&snapshot.autopilot, &snapshot.sensors);
    match ap.guide.and_then(|guide| over_slope(&guide, s)) {
        Some(over) => over < 0.0,
        None => match ap.vertical_mode {
            // Not while it comes back: with all its power the wing may settle at the angle as it does.
            VerticalMode::Altitude => {
                ap.altitude - s.altitude_indicated > LOW && s.vertical_speed < COMES_BACK
            }
            VerticalMode::VerticalSpeed => ap.vertical_speed > 0.0,
            VerticalMode::Off => false,
        },
    }
}

/// Whether it's far off the altitude it holds and isn't coming back.
fn off_altitude(snapshot: &SimulationSnapshot) -> bool {
    let (ap, s) = (&snapshot.autopilot, &snapshot.sensors);
    let sloped = ap.guide.is_some_and(|guide| guide.slope.is_some());
    let low = ap.altitude - s.altitude_indicated;
    ap.vertical_mode == VerticalMode::Altitude
        && !sloped
        && low.abs() > OFF
        && s.vertical_speed * low.signum() < COMES_BACK
}

impl LowSpeed {
    /// Looks at the flight as `snapshot` has it, on the autopilot's `law`.
    pub fn look(&mut self, snapshot: &SimulationSnapshot, law: Law) {
        let (ap, s) = (&snapshot.autopilot, &snapshot.sensors);
        let (now, speed_held) = (s.time, ap.throttle_hold);
        let dt = now - self.seen;
        let guarded = if speed_held { law == Law::SlowestSpeed } else { law.follows() };
        if !(guarded && ap.enabled && speed_held == self.speed_held && (0.0..JUMP_S).contains(&dt)) {
            *self = Self { seen: now, speed_held, ..Self::default() };
            return;
        }
        self.seen = now;
        let (back, off, clear_s) = if speed_held {
            let faster = self.slowest.aimed(ap.airspeed, s, dt) - ap.airspeed;
            let least = if self.lit { AS_CHOSEN } else { FASTER };
            (
                faster > least || climbing(snapshot) && out_of_power(s, snapshot.controls.throttle),
                false,
                AS_CHOSEN_S,
            )
        } else {
            let held_back =
                if law == Law::SlowestSpeed { past(s) > -SHORT_OF_LIMIT } else { s.alpha > HELD_BACK };
            (climbing(snapshot) && held_back, off_altitude(snapshot), CLEAR_S)
        };
        let lasts = |since: f64, so: bool| if so { since + dt } else { 0.0 };
        self.held_back = lasts(self.held_back, back);
        self.off = lasts(self.off, off);
        self.clear = lasts(self.clear, !back && !off);
        if self.held_back >= HELD_BACK_S || self.off >= OFF_S {
            self.lit = true;
        } else if self.clear >= clear_s {
            self.lit = false;
        }
    }

    pub fn lit(&self) -> bool {
        self.lit
    }
}
