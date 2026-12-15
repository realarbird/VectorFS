//! `--smoke-window` (`docs/design/m8-windowed-smoke.md`): a windowed `--ui` launch that quits by
//! its own exit path once the product UI has been presented, with a watchdog that ends the process
//! if a stage runs over its time.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Frames presented with the UI before the smoke quits.
pub const FRAMES: u32 = 3;
/// From launch to the last of those frames.
pub const REACH_LIMIT: Duration = Duration::from_secs(300);
/// From the quit request to the process ending.
pub const QUIT_LIMIT: Duration = Duration::from_secs(20);
/// How often the watchdog looks.
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// The smoke's count and limits, without a window or a thread.
#[derive(Clone, Copy, Debug)]
pub struct Smoke {
    launched: Instant,
    frames: u32,
    quit_at: Option<Instant>,
}

impl Smoke {
    pub const fn new(launched: Instant) -> Self {
        Self { launched, frames: 0, quit_at: None }
    }

    /// A frame with the UI was presented at `now`. True once: when it's the [`FRAMES`]th, which
    /// asks the app to quit.
    pub fn presented(&mut self, now: Instant) -> bool {
        if self.quit_at.is_some() {
            return false;
        }
        self.frames += 1;
        let quit = self.frames >= FRAMES;
        if quit {
            self.quit_at = Some(now);
        }
        quit
    }

    /// The watchdog's verdict at `now`: `None` while within the limits, or the exit code and
    /// message for the stage that ran over. Once quitting, only the quit's limit applies.
    pub fn overdue(&self, now: Instant) -> Option<(i32, String)> {
        match self.quit_at {
            Some(quit) => (now.saturating_duration_since(quit) >= QUIT_LIMIT).then(|| {
                (3, format!("smoke-window: still running {} s after quitting", QUIT_LIMIT.as_secs()))
            }),
            None => (now.saturating_duration_since(self.launched) >= REACH_LIMIT)
                .then(|| (2, format!("smoke-window: no frame of the UI within {} s", REACH_LIMIT.as_secs()))),
        }
    }
}

/// The running smoke: its state, shared with the watchdog thread.
pub struct Window {
    smoke: Arc<Mutex<Smoke>>,
    launched: Instant,
}

impl Window {
    /// Starts the watchdog. It only reads the state and ends the process: it never touches the
    /// window or the GPU.
    pub fn start(launched: Instant) -> std::io::Result<Self> {
        let smoke = Arc::new(Mutex::new(Smoke::new(launched)));
        let watched = Arc::clone(&smoke);
        std::thread::Builder::new().name("smoke-window watchdog".to_owned()).spawn(move || {
            loop {
                std::thread::sleep(WATCH_EVERY);
                let verdict = watched.lock().unwrap_or_else(PoisonError::into_inner).overdue(Instant::now());
                if let Some((code, message)) = verdict {
                    log::error!("{message}");
                    eprintln!("{message}");
                    std::process::exit(code);
                }
            }
        })?;
        Ok(Self { smoke, launched })
    }

    /// A frame with the UI on `screen` was presented. True when the app should quit now, after
    /// saying so.
    pub fn presented(&self, screen: &str) -> bool {
        let now = Instant::now();
        let quit = self.smoke.lock().unwrap_or_else(PoisonError::into_inner).presented(now);
        if quit {
            let seconds = now.saturating_duration_since(self.launched).as_secs_f64();
            let line = format!(
                "smoke-window: {screen} drawn in {FRAMES} frames, {seconds:.1} s after launch; quitting"
            );
            log::info!("{line}");
            println!("{line}");
        }
        quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(launched: Instant, seconds: u64) -> Instant {
        launched + Duration::from_secs(seconds)
    }

    /// Gate 1(a): the third frame asks to quit, and nothing before or after it does.
    #[test]
    fn the_third_frame_asks_to_quit_once() {
        let launched = Instant::now();
        let mut smoke = Smoke::new(launched);
        assert!(!smoke.presented(at(launched, 1)));
        assert!(!smoke.presented(at(launched, 2)));
        assert!(smoke.presented(at(launched, 3)));
        for s in 4..10 {
            assert!(!smoke.presented(at(launched, s)), "frame at {s} s asked to quit again");
        }
    }

    /// Gate 1(b): without the third frame, the launch limit ends it at 300 s and not before.
    #[test]
    fn no_ui_frame_in_time_exits_2_at_the_limit() {
        let launched = Instant::now();
        let mut smoke = Smoke::new(launched);
        assert!(!smoke.presented(at(launched, 5)));
        assert!(!smoke.presented(at(launched, 6)));
        assert_eq!(smoke.overdue(at(launched, 299)), None);
        let (code, message) = smoke.overdue(at(launched, 300)).expect("overdue at the limit");
        assert_eq!(code, 2);
        assert!(message.contains("no frame of the UI within 300 s"), "{message}");
    }

    /// Gate 1(c): after the quit request, the quit limit ends it at 20 s and not before.
    #[test]
    fn a_quit_that_hangs_exits_3_at_the_limit() {
        let launched = Instant::now();
        let mut smoke = Smoke::new(launched);
        for s in 8..=10 {
            smoke.presented(at(launched, s));
        }
        let quit = at(launched, 10);
        assert_eq!(smoke.overdue(quit + Duration::from_secs(19)), None);
        let (code, message) = smoke.overdue(quit + Duration::from_secs(20)).expect("overdue at the limit");
        assert_eq!(code, 3);
        assert!(message.contains("still running 20 s after quitting"), "{message}");
    }

    /// Gate 1(d): once quitting, the launch limit no longer applies.
    #[test]
    fn quitting_late_is_held_to_the_quit_limit_alone() {
        let launched = Instant::now();
        let mut smoke = Smoke::new(launched);
        for s in 288..=290 {
            smoke.presented(at(launched, s));
        }
        assert_eq!(smoke.overdue(at(launched, 305)), None, "the launch limit applied after the quit");
        assert_eq!(smoke.overdue(at(launched, 310)).map(|(code, _)| code), Some(3));
    }
}
