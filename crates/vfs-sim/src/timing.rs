//! The M7 contact solve and wind evaluation own times (m7-adapter-step6.md, G; m7-wind-admission.md,
//! Gate 7.6), with the `timing` feature only: the clock is read around each solve/component, and the
//! time spent adds up per thread until [`take`] / [`take_wind`] returns it. Without the feature there
//! is no clock code.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

/// One tick's wind-evaluation timing breakdown, accumulated per thread under `--features timing`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindTiming {
    pub total: Duration,
    pub dryden: Duration,
    pub ridge: Duration,
    pub thermals: Duration,
}

thread_local! {
    static TOTAL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static WIND_TOTAL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static WIND_DRYDEN: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static WIND_RIDGE: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    static WIND_THERMALS: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// The time this thread has spent in the contact solve since the last call, which it clears.
pub fn take() -> Duration {
    TOTAL.with(|total| total.replace(Duration::ZERO))
}

/// The time this thread has spent in M7 wind evaluation since the last call, which it clears.
pub fn take_wind() -> WindTiming {
    WindTiming {
        total: WIND_TOTAL.with(|t| t.replace(Duration::ZERO)),
        dryden: WIND_DRYDEN.with(|t| t.replace(Duration::ZERO)),
        ridge: WIND_RIDGE.with(|t| t.replace(Duration::ZERO)),
        thermals: WIND_THERMALS.with(|t| t.replace(Duration::ZERO)),
    }
}

/// Adds the time from its start to its drop to the thread's total, whichever way the solve
/// returns.
pub(crate) struct Clock(Instant);

impl Clock {
    pub(crate) fn start() -> Self {
        Self(Instant::now())
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        let spent = self.0.elapsed();
        TOTAL.with(|total| total.set(total.get() + spent));
    }
}

#[derive(Clone, Copy)]
pub(crate) enum WindSlot {
    Total,
    Dryden,
    Ridge,
    Thermals,
}

/// Adds the time from its start to its drop to one of the thread's wind timing slots.
pub(crate) struct WindClock {
    started: Instant,
    slot: WindSlot,
}

impl WindClock {
    pub(crate) fn start(slot: WindSlot) -> Self {
        Self { started: Instant::now(), slot }
    }
}

impl Drop for WindClock {
    fn drop(&mut self) {
        let spent = self.started.elapsed();
        let target = match self.slot {
            WindSlot::Total => &WIND_TOTAL,
            WindSlot::Dryden => &WIND_DRYDEN,
            WindSlot::Ridge => &WIND_RIDGE,
            WindSlot::Thermals => &WIND_THERMALS,
        };
        target.with(|total| total.set(total.get() + spent));
    }
}
