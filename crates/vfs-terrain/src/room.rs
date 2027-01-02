//! How many of a thing stay built or loaded: it follows how many are in use (docs/design/m8-ground-pictures.md).

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// How fast the room comes down when fewer are in use, a second. A glance at the sky then costs nothing.
const FALLS: f32 = 60.0;
/// A pause between two frames counts as this long at most.
const LONGEST_FRAME: Duration = Duration::from_millis(250);

/// Room for some times as many as are in use, within limits: up at once, down slowly.
pub(crate) struct Room {
    times: f32,
    limits: RangeInclusive<usize>,
    wanted: f32,
    last: Instant,
}

impl Room {
    pub fn new(times: f32, limits: RangeInclusive<usize>, now: Instant) -> Self {
        Self { times, limits, wanted: 0.0, last: now }
    }

    #[cfg(test)]
    pub fn limits(&self) -> RangeInclusive<usize> {
        self.limits.clone()
    }

    /// Once a frame, given how many are in use, how many may stay.
    pub fn next(&mut self, used: usize, now: Instant) -> usize {
        let time = (now - self.last).min(LONGEST_FRAME).as_secs_f32();
        self.last = now;
        self.wanted = (self.times * used as f32).max(self.wanted - FALLS * time);
        (self.wanted as usize).clamp(*self.limits.start(), *self.limits.end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_follows_what_is_in_use_up_at_once_and_down_slowly() {
        let start = Instant::now();
        let mut room = Room::new(2.0, 5600..=8000, start);
        let mut frame = 0;
        let mut next = |used: usize| {
            frame += 1;
            room.next(used, start + frame * Duration::from_micros(16_667))
        };
        assert_eq!([next(0), next(912), next(2800)], [5600; 3], "a small window's");
        assert_eq!([next(3531), next(5808)], [7062, 8000]);
        // A look aside for ten seconds, where a quarter is in use.
        let low = (0..600).map(|_| next(1500)).min();
        assert_eq!(low, Some(8000));
        assert_eq!([next(5808), next(5808)], [8000; 2]);
        // It does come down, in the end.
        assert_eq!((0..6600).map(|_| next(1500)).last(), Some(5600));
        assert_eq!(Room::new(2.0, 1400..=1400, start).next(900, start), 1400);
        assert_eq!(Room::new(4.0, 5600..=8000, start).next(1631, start), 6524);
    }

    /// The lead's: the same ten seconds at 15 and at 120 frames a second come to the same room.
    #[test]
    fn the_room_comes_down_by_time_and_not_by_frames() {
        let start = Instant::now();
        let full = || {
            let mut room = Room::new(4.0, 5600..=8000, start);
            assert_eq!(room.next(1950, start), 7800);
            room
        };
        let [slow, fast] = [15, 120].map(|rate: u32| {
            let mut room = full();
            (1..=10 * rate).map(|i| room.next(0, start + i * Duration::from_secs(1) / rate)).last().unwrap()
        });
        assert!(slow.abs_diff(7200) <= 72 && fast.abs_diff(slow) <= 72, "{slow} and {fast}");
        // A minute's pause isn't a minute of falling.
        assert_eq!(full().next(0, start + Duration::from_secs(60)), 7785);
    }
}
