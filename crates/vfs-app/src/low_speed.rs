//! The autopilot's LOW SPD sign (docs/design/m8-autopilot-guard-sign.md). With the airspeed not held, the
//! newer altitude hold gives up its climb rather than stall the wing, and nothing else says so.

use vfs_core::math::{DEG, FOOT};
use vfs_core::types::{SimulationSnapshot, VerticalMode};
use vfs_sim::guide::over_slope;

/// The angle of attack from which the hold gives up a tenth of its climb or more, radians. It gives up none
/// at 7° and all of it at 10°.
const HELD_BACK: f64 = 7.3 * DEG;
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
/// A longer step of the flight's time than this between two looks is another flight, seconds.
const JUMP_S: f64 = 5.0;

/// Whether the sign is lit, and how long what it goes by has been so, in the flight's seconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct LowSpeed {
    lit: bool,
    held_back: f64,
    off: f64,
    clear: f64,
    /// The flight's time at the last look.
    seen: f64,
}

/// Whether a climb is wanted that the wing's angle holds back.
fn held_back(snapshot: &SimulationSnapshot) -> bool {
    let (ap, s) = (&snapshot.autopilot, &snapshot.sensors);
    let wanted = match ap.guide.and_then(|guide| over_slope(&guide, s)) {
        Some(over) => over < 0.0,
        None => match ap.vertical_mode {
            // Not while it comes back: with all its power the wing may settle at the angle as it does.
            VerticalMode::Altitude => {
                ap.altitude - s.altitude_indicated > LOW && s.vertical_speed < COMES_BACK
            }
            VerticalMode::VerticalSpeed => ap.vertical_speed > 0.0,
            VerticalMode::Off => false,
        },
    };
    wanted && s.alpha > HELD_BACK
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
    /// Looks at the flight as `snapshot` has it. `guarded` is whether it's on the newer altitude hold.
    pub fn look(&mut self, snapshot: &SimulationSnapshot, guarded: bool) {
        let ap = &snapshot.autopilot;
        let now = snapshot.sensors.time;
        let dt = now - self.seen;
        if !(guarded && ap.enabled && !ap.throttle_hold && (0.0..JUMP_S).contains(&dt)) {
            *self = Self { seen: now, ..Self::default() };
            return;
        }
        self.seen = now;
        let (back, off) = (held_back(snapshot), off_altitude(snapshot));
        let lasts = |since: f64, so: bool| if so { since + dt } else { 0.0 };
        self.held_back = lasts(self.held_back, back);
        self.off = lasts(self.off, off);
        self.clear = lasts(self.clear, !back && !off);
        if self.held_back >= HELD_BACK_S || self.off >= OFF_S {
            self.lit = true;
        } else if self.clear >= CLEAR_S {
            self.lit = false;
        }
    }

    pub fn lit(&self) -> bool {
        self.lit
    }
}
