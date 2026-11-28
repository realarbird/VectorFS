//! Per-frame work paced by time rather than by frames: what bounds a hitch at 60 frames a second
//! would, at a software renderer's frame or two a second, leave work waiting for minutes.

use std::time::{Duration, Instant};

/// How much work a frame may do: `per_frame` for each sixtieth of a second since the last
/// (`since_last`, none the first time), never less than `per_frame` and never more than `most`.
/// So at 60 frames a second it is `per_frame`, the hitch staying a like share of a slower frame.
pub fn allowance(per_frame: usize, most: usize, since_last: Option<Duration>) -> usize {
    let frames = since_last.map_or(1.0, |d| d.as_secs_f64() * 60.0);
    ((frames * per_frame as f64).ceil() as usize).clamp(per_frame, most.max(per_frame))
}

/// The time of the last paced frame, for its [`allowance`].
#[derive(Debug, Default)]
pub struct Pace {
    last: Option<Instant>,
}

impl Pace {
    /// This frame's allowance, counting from the last call.
    pub fn next(&mut self, per_frame: usize, most: usize) -> usize {
        let now = Instant::now();
        let n = allowance(per_frame, most, self.last.map(|then| now - then));
        self.last = Some(now);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_keeps_pace_with_slow_frames_within_a_bound() {
        let at = |per_frame, most, ms| allowance(per_frame, most, Some(Duration::from_millis(ms)));
        assert_eq!(allowance(24, 240, None), 24);
        assert_eq!(at(24, 240, 1), 24, "never less than a frame's");
        assert_eq!(at(24, 240, 16), 24);
        assert_eq!(at(24, 240, 33), 48);
        assert_eq!(at(24, 240, 100), 144);
        assert_eq!(at(24, 240, 3000), 240, "a software frame's, bounded");
        assert_eq!(at(1, 8, 16), 1);
        assert_eq!(at(1, 8, 50), 3);
        assert_eq!(at(1, 8, 3000), 8);
        assert_eq!(at(4, 2, 3000), 4, "the bound is never below a frame's");
    }
}
