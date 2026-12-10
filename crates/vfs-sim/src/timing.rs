//! The M7 contact solve's own time (m7-adapter-step6.md, G), with the `timing` feature only:
//! the clock is read around every solve, and the time spent in them adds up per thread until
//! [`take`] returns it. Without the feature there is no clock code.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

thread_local! {
    static TOTAL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// The time this thread has spent in the contact solve since the last call, which it clears.
pub fn take() -> Duration {
    TOTAL.with(|total| total.replace(Duration::ZERO))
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
