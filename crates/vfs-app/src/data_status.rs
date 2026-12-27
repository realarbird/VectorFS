//! Which streamed data is missing: each source's failing tiles, held for a while before they
//! count, so a retry that succeeds never shows (docs/design/m8-data-status.md). The log says
//! once when a source goes missing and once when it's back, in place of a line per tile; the
//! UI's notice reads [`DataStatus::missing`].

use std::time::{Duration, Instant};

/// How long a source must have failing tiles before it's missing. A failed tile is retried
/// after 4 s, so a transient failure clears well before this.
pub const SHOW_AFTER: Duration = Duration::from_secs(10);
/// How long a missing source must have none failing before it's back.
pub const CLEAR_AFTER: Duration = Duration::from_secs(5);
/// How often the log repeats that a source is still missing.
pub const SUMMARY_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Elevation,
    Imagery,
    LandCover,
    /// The region's vector tiles (docs/design/m8-data-status-2.md).
    Buildings,
}

impl Source {
    const ALL: [Self; 4] = [Self::Elevation, Self::Imagery, Self::LandCover, Self::Buildings];

    pub fn name(self) -> &'static str {
        match self {
            Self::Elevation => "elevation",
            Self::Imagery => "imagery",
            Self::LandCover => "land cover",
            Self::Buildings => "buildings",
        }
    }
}

/// A missing source: how many of its wanted tiles were failing when last seen, and its last error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub source: Source,
    pub tiles: usize,
    pub last_error: Option<String>,
}

/// What an update wrote to the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Missing,
    StillMissing,
    Back,
}

#[derive(Default)]
struct State {
    /// Since when it has had failing tiles without a break.
    failing_since: Option<Instant>,
    /// Since when a missing source has had none failing without a break.
    clear_since: Option<Instant>,
    missing: bool,
    /// When the log last said it's missing.
    said: Option<Instant>,
    /// The last nonzero count, which a missing source shows while it clears.
    tiles: usize,
    last_error: Option<String>,
}

#[derive(Default)]
pub struct DataStatus {
    states: [State; 4],
}

impl DataStatus {
    /// Takes `source`'s failing count and last error at `now`, logging and returning any change.
    pub fn update(
        &mut self,
        source: Source,
        failing: usize,
        last_error: Option<&str>,
        now: Instant,
    ) -> Option<Event> {
        let state = &mut self.states[source as usize];
        if let Some(error) = last_error
            && state.last_error.as_deref() != Some(error)
        {
            state.last_error = Some(error.to_owned());
        }
        let event = if failing > 0 {
            state.tiles = failing;
            state.clear_since = None;
            let since = *state.failing_since.get_or_insert(now);
            if !state.missing && now.duration_since(since) >= SHOW_AFTER {
                state.missing = true;
                Some(Event::Missing)
            } else if state.missing
                && state.said.is_some_and(|said| now.duration_since(said) >= SUMMARY_EVERY)
            {
                Some(Event::StillMissing)
            } else {
                None
            }
        } else {
            state.failing_since = None;
            let since = state.missing.then(|| *state.clear_since.get_or_insert(now));
            if since.is_some_and(|since| now.duration_since(since) >= CLEAR_AFTER) {
                *state = State { last_error: state.last_error.take(), ..State::default() };
                Some(Event::Back)
            } else {
                None
            }
        };
        let error = state.last_error.as_deref().unwrap_or("none");
        match event {
            Some(Event::Missing) => {
                state.said = Some(now);
                log::warn!(
                    "streamed data missing: {}, {} tiles (last error: {error})",
                    source.name(),
                    failing
                );
            }
            Some(Event::StillMissing) => {
                state.said = Some(now);
                log::warn!(
                    "streamed data still missing: {}, {} tiles (last error: {error})",
                    source.name(),
                    failing
                );
            }
            Some(Event::Back) => log::info!("streamed data back: {}", source.name()),
            None => {}
        }
        event
    }

    /// The missing sources, for the UI's notice.
    pub fn missing(&self) -> Vec<Missing> {
        Source::ALL
            .into_iter()
            .zip(&self.states)
            .filter(|(_, state)| state.missing)
            .map(|(source, state)| Missing {
                source,
                tiles: state.tiles,
                last_error: state.last_error.clone(),
            })
            .collect()
    }

    /// One line for the developer overlay, when anything is missing.
    pub fn line(&self) -> Option<String> {
        let missing = self.missing();
        let last = missing.iter().rev().find_map(|m| m.last_error.clone());
        let sources: Vec<String> =
            missing.iter().map(|m| format!("{} ({} tiles)", m.source.name(), m.tiles)).collect();
        (!sources.is_empty()).then(|| {
            let mut line = format!("Missing: {}.", sources.join(", "));
            if let Some(error) = last {
                line.push_str(&format!(" Last error: {error}"));
            }
            line
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: f64) -> Instant {
        start + Duration::from_secs_f64(seconds)
    }

    /// Updates `source` at each time in `times` (seconds after `start`) with `failing`, and
    /// returns the events with their times.
    fn run(
        status: &mut DataStatus,
        source: Source,
        start: Instant,
        times: impl IntoIterator<Item = f64>,
        failing: usize,
    ) -> Vec<(f64, Event)> {
        times
            .into_iter()
            .filter_map(|t| status.update(source, failing, Some("offline"), at(start, t)).map(|e| (t, e)))
            .collect()
    }

    /// Every 0.1 s from `from` up to and including `to`.
    fn every_tenth(from: f64, to: f64) -> impl Iterator<Item = f64> {
        let (from, to) = ((from * 10.0).round() as i64, (to * 10.0).round() as i64);
        (from..=to).map(|t| t as f64 / 10.0)
    }

    /// m8-data-status.md, gate 2.
    #[test]
    fn a_source_is_missing_after_ten_seconds_and_back_after_five_clear() {
        let start = Instant::now();
        let mut status = DataStatus::default();
        let source = Source::Elevation;

        assert_eq!(run(&mut status, source, start, every_tenth(0.0, 9.9), 3), vec![]);
        assert!(status.missing().is_empty(), "not missing after 9.9 s");
        assert_eq!(run(&mut status, source, start, [10.0], 3), vec![(10.0, Event::Missing)]);
        assert_eq!(status.missing(), vec![Missing { source, tiles: 3, last_error: Some("offline".into()) }]);

        assert_eq!(run(&mut status, source, start, every_tenth(10.1, 69.9), 3), vec![]);
        assert_eq!(run(&mut status, source, start, [70.0], 3), vec![(70.0, Event::StillMissing)]);
        assert_eq!(run(&mut status, source, start, every_tenth(70.1, 79.9), 3), vec![]);

        assert_eq!(run(&mut status, source, start, every_tenth(80.0, 84.9), 0), vec![]);
        assert_eq!(status.missing().len(), 1, "still missing at 84.9 s");
        assert_eq!(run(&mut status, source, start, [85.0], 0), vec![(85.0, Event::Back)]);
        assert!(status.missing().is_empty() && status.line().is_none());
    }

    /// m8-data-status.md, gate 2: a failure that clears within the delay never shows.
    #[test]
    fn a_transient_failure_is_never_missing() {
        let start = Instant::now();
        let mut status = DataStatus::default();
        assert_eq!(run(&mut status, Source::Imagery, start, every_tenth(0.0, 4.0), 7), vec![]);
        assert_eq!(run(&mut status, Source::Imagery, start, every_tenth(4.1, 100.0), 0), vec![]);
        assert!(status.missing().is_empty());
    }

    /// m8-data-status.md, gate 2, and m8-data-status-2.md, gate 2 (buildings): each source has
    /// its own state and lines.
    #[test]
    fn sources_are_missing_each_on_their_own() {
        let start = Instant::now();
        let mut status = DataStatus::default();
        let mut events = Vec::new();
        for t in every_tenth(0.0, 20.0) {
            let now = at(start, t);
            for (source, failing, from) in [
                (Source::Elevation, 412, 0.0),
                (Source::Imagery, 2600, 3.0),
                (Source::LandCover, 5, 6.0),
                (Source::Buildings, 89, 9.0),
            ] {
                let failing = if t >= from { failing } else { 0 };
                if let Some(event) = status.update(source, failing, Some("offline"), now) {
                    events.push((t, source, event));
                }
            }
        }
        assert_eq!(
            events,
            vec![
                (10.0, Source::Elevation, Event::Missing),
                (13.0, Source::Imagery, Event::Missing),
                (16.0, Source::LandCover, Event::Missing),
                (19.0, Source::Buildings, Event::Missing),
            ]
        );
        assert_eq!(
            status.line().as_deref(),
            Some(
                "Missing: elevation (412 tiles), imagery (2600 tiles), land cover (5 tiles), buildings (89 \
                 tiles). Last error: offline"
            )
        );
    }

    /// m8-linked-cache.md, LC4: a map whose folder can't be opened is missing, with its reason.
    #[test]
    fn a_map_that_can_t_open_its_folder_is_missing() {
        use vfs_world::vector::{VectorConfig, VectorRegion, VectorStream};
        let file = std::env::temp_dir().join(format!("vfs-no-folder-{}", std::process::id()));
        std::fs::write(&file, b"a file").unwrap();
        let key = vfs_world::tiles::TileKey { z: 14, x: 4960, y: 6059 };
        let region = VectorRegion::new([key]).unwrap();
        let mut stream = VectorStream::new(VectorConfig::public(file.clone(), region).unwrap()).unwrap();
        let (start, mut status) = (Instant::now(), DataStatus::default());
        while stream.status().last_error.is_none() {
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::yield_now();
        }
        for (after, missing) in [(0.0, 0), (9.9, 0), (10.0, 1)] {
            stream.want([(key, 1.0)]);
            let now = stream.status();
            status.update(Source::Buildings, now.failing, now.last_error.as_deref(), at(start, after));
            assert_eq!(status.missing().len(), missing, "{after} s");
        }
        assert!(status.line().unwrap().contains("vector IO: "), "{:?}", status.line());
        std::fs::remove_file(file).unwrap();
    }
}
