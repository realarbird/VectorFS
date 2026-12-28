//! Which streamed data is missing: each source's failing tiles, held for a while before they
//! count, so a retry that succeeds never shows (docs/design/m8-data-status.md). The log says
//! once when a source goes missing and once when it's back, in place of a line per tile; the
//! player's notice is [`DataStatus::notice`] (docs/design/m8-missing-data-notice.md).

use std::time::{Duration, Instant};

use vfs_sim::engine::PauseReason;

/// How long a source must have failing tiles before it's missing. A failed tile is retried
/// after 4 s, so a transient failure clears well before this.
pub const SHOW_AFTER: Duration = Duration::from_secs(10);
/// How long a missing source must have none failing before it's back.
pub const CLEAR_AFTER: Duration = Duration::from_secs(5);
/// How often the log repeats that a source is still missing.
pub const SUMMARY_EVERY: Duration = Duration::from_secs(60);

/// How long a flight stands paused for the ground ahead before the notice says so.
pub const AHEAD_AFTER: Duration = Duration::from_secs(1);
/// What a notice of data that can't be fetched ends with.
const NO_CONNECTION: &str = "This usually means there's no internet connection.";

/// Whether a flight stands still for ground that isn't there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    No,
    /// Held for its start, without the ground under it.
    Start,
    /// Paused in flight, without the ground ahead.
    Ahead,
}

impl Waiting {
    /// `loading`: the flight is held for its start; `ground_ready`: whether the ground under it is
    /// there, asked only then; `held`: by the player, or stopped; `paused` with the engine's reason.
    pub fn of(
        loading: bool,
        ground_ready: impl FnOnce() -> bool,
        held: bool,
        paused: bool,
        pause: Option<&PauseReason>,
    ) -> Self {
        if loading {
            if ground_ready() { Self::No } else { Self::Start }
        } else if !held && paused && matches!(pause, Some(PauseReason::TerrainUnavailable { .. })) {
            Self::Ahead
        } else {
            Self::No
        }
    }
}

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

    /// What a player would call it.
    fn plain_name(self) -> &'static str {
        match self {
            Self::Elevation => "ground heights",
            Self::Imagery => "satellite pictures",
            Self::LandCover => "ground cover",
            Self::Buildings => "buildings, trees and water",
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
    /// Since when the flight has stood paused for the ground ahead.
    ahead_since: Option<Instant>,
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

    /// The player's notice at `now`, and whether it stays for as long as it holds, as one that says
    /// why the flight waits does.
    pub fn notice(&mut self, waiting: Waiting, now: Instant) -> Option<(String, bool)> {
        self.ahead_since = (waiting == Waiting::Ahead).then(|| self.ahead_since.unwrap_or(now));
        let no_ground = self.states[Source::Elevation as usize].missing;
        // A pause too short to read says nothing, and leaves the list as it was.
        let paused = self.ahead_since.is_some_and(|since| now.duration_since(since) >= AHEAD_AFTER);
        let waits = match waiting {
            Waiting::Start if no_ground => Some(format!(
                "The ground here can't be loaded, so the flight can't start yet. VectorFS keeps trying. {NO_CONNECTION}"
            )),
            Waiting::Ahead if paused && no_ground => Some(format!(
                "Paused: the ground ahead can't be loaded. VectorFS keeps trying. {NO_CONNECTION}"
            )),
            Waiting::Ahead if paused => Some("Paused until the ground ahead has loaded.".to_owned()),
            _ => None,
        };
        if let Some(words) = waits {
            return Some((words, true));
        }
        let missing: Vec<&str> = self.missing().iter().map(|m| m.source.plain_name()).collect();
        (!missing.is_empty())
            .then(|| (format!("Some scenery isn't loaded: {}. {NO_CONNECTION}", missing.join(", ")), false))
    }

    /// The missing sources.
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
    use vfs_sim::GroundSolveFailure;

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

    /// `status` with each of `sources` missing at the time it returns.
    fn with_missing(start: Instant, sources: &[Source]) -> (DataStatus, Instant) {
        let mut status = DataStatus::default();
        for &source in sources {
            run(&mut status, source, start, [0.0, 10.0], 3);
        }
        (status, at(start, 10.0))
    }

    /// m8-missing-data-notice.md, MN1.
    #[test]
    fn mn1_the_notice_s_words() {
        use Source::{Buildings, Elevation, Imagery, LandCover};
        let start = Instant::now();
        let words = |waiting, sources: &[Source]| {
            let (mut status, now) = with_missing(start, sources);
            status.notice(waiting, now);
            status.notice(waiting, now + AHEAD_AFTER)
        };
        let not_loaded = |list: &str| {
            Some((
                format!(
                    "Some scenery isn't loaded: {list}. This usually means there's no internet connection."
                ),
                false,
            ))
        };
        let waits = |words: &str| Some((words.to_owned(), true));
        assert_eq!(words(Waiting::No, &[]), None);
        assert_eq!(words(Waiting::Start, &[]), None);
        assert_eq!(words(Waiting::No, &[Elevation]), not_loaded("ground heights"));
        for waiting in [Waiting::No, Waiting::Start] {
            assert_eq!(words(waiting, &[Imagery]), not_loaded("satellite pictures"));
            assert_eq!(words(waiting, &[LandCover]), not_loaded("ground cover"));
            assert_eq!(words(waiting, &[Buildings]), not_loaded("buildings, trees and water"));
        }
        let all = [Elevation, Imagery, LandCover, Buildings];
        assert_eq!(
            words(Waiting::No, &all),
            not_loaded("ground heights, satellite pictures, ground cover, buildings, trees and water")
        );
        let start_waits = waits(
            "The ground here can't be loaded, so the flight can't start yet. VectorFS keeps trying. This \
             usually means there's no internet connection.",
        );
        let ahead_waits = waits(
            "Paused: the ground ahead can't be loaded. VectorFS keeps trying. This usually means there's \
             no internet connection.",
        );
        for sources in [&all[..1], &all] {
            assert_eq!(words(Waiting::Start, sources), start_waits);
            assert_eq!(words(Waiting::Ahead, sources), ahead_waits);
        }
        for sources in [&[][..], &all[1..]] {
            assert_eq!(words(Waiting::Ahead, sources), waits("Paused until the ground ahead has loaded."));
        }
    }

    /// m8-missing-data-notice.md, MN2.
    #[test]
    fn mn2_the_notice_s_times() {
        let start = Instant::now();
        let mut status = DataStatus::default();
        let mut has = |failing: usize, times: &[f64]| {
            for &t in times {
                status.update(Source::Imagery, failing, (failing > 0).then_some("offline"), at(start, t));
            }
            status.notice(Waiting::No, at(start, *times.last().unwrap())).is_some()
        };
        assert!(!has(3, &[0.0, 9.9]));
        assert!(has(3, &[10.0]));
        assert!(has(0, &[20.0, 24.9]));
        assert!(!has(0, &[25.0]));

        let mut status = DataStatus::default();
        let mut paused = |waiting, t| status.notice(waiting, at(start, t)).is_some();
        assert!(!paused(Waiting::Ahead, 0.0) && !paused(Waiting::Ahead, 0.9));
        assert!(paused(Waiting::Ahead, 1.0));
        assert!(!paused(Waiting::No, 1.1), "gone with the pause");
        assert!(!paused(Waiting::Ahead, 1.2) && !paused(Waiting::Ahead, 2.1), "a new pause counts anew");
        assert!(paused(Waiting::Ahead, 2.2));
    }

    /// Gate BO4 of m8-back-after-an-outage.md: with the heights missing too, a pause under a second
    /// leaves the list as it is, and its 20 s run on.
    #[test]
    fn bo4_a_short_pause_changes_nothing() {
        use vfs_ui::InFlightHud;
        let (mut status, now) = with_missing(Instant::now(), &[Source::Elevation, Source::Imagery]);
        let list = status.notice(Waiting::No, now).unwrap();
        assert!(!list.1);
        assert_eq!(status.notice(Waiting::Ahead, at(now, 5.0)).as_ref(), Some(&list));
        assert_eq!(status.notice(Waiting::Ahead, at(now, 5.9)).as_ref(), Some(&list));
        let (words, stays) = status.notice(Waiting::Ahead, at(now, 6.0)).unwrap();
        assert!(stays && words.starts_with("Paused: the ground ahead can't be loaded."), "{words}");

        let mut hud = InFlightHud::new();
        let mut shown = 0.0;
        for tenth in 0..400 {
            let t = f64::from(tenth) / 10.0;
            let waiting = if (5.0..5.9).contains(&t) { Waiting::Ahead } else { Waiting::No };
            let (words, stays) = status.notice(waiting, at(now, 10.0 + t)).unwrap();
            hud.set_data_notice(Some(words), stays);
            hud.tick(0.1);
            shown += if hud.is_visible() { 0.1 } else { 0.0 };
        }
        assert!((19.8..=20.2).contains(&shown), "the list was there for {shown} s");
    }

    /// m8-missing-data-notice.md, MN3.
    #[test]
    fn mn3_only_ground_that_isn_t_there_is_waited_for() {
        let ground = PauseReason::TerrainUnavailable { tile_key: "14/0/0".into() };
        let solve =
            PauseReason::GroundSolveFailed { tick: 1, substep: 0, reason: GroundSolveFailure::SingularBlock };
        let never = || -> bool { panic!("asked only for a start") };
        assert_eq!(Waiting::of(true, || false, true, false, None), Waiting::Start);
        assert_eq!(Waiting::of(true, || true, true, false, None), Waiting::No, "the seed's ground");
        assert_eq!(Waiting::of(false, never, false, true, Some(&ground)), Waiting::Ahead);
        assert_eq!(Waiting::of(false, never, true, true, Some(&ground)), Waiting::No, "held");
        assert_eq!(Waiting::of(false, never, false, false, Some(&ground)), Waiting::No, "flying again");
        for pause in [None, Some(&PauseReason::Crashed), Some(&solve)] {
            assert_eq!(Waiting::of(false, never, false, true, pause), Waiting::No, "{pause:?}");
        }
    }

    /// m8-missing-data-notice.md, MN5: the longest words, over the taxiways', clear of the credits.
    #[test]
    fn mn5_both_notices_fit_beside_the_credits() {
        use vfs_ui::{Credits, InFlightHud, UiFonts, vello::Scene};
        let sources = [Source::Elevation, Source::Imagery, Source::LandCover, Source::Buildings];
        let (mut status, now) = with_missing(Instant::now(), &sources);
        let taxiways =
            |missing: crate::pavement::Missing| format!("{} {}", crate::pavement::NOTICE, missing.reason());
        let credits = crate::window_credits(true, true, true);
        let mut fonts = UiFonts::new();
        for (width, height) in [(1280, 720), (1920, 1080), (3024, 1964)] {
            for scale in [1.0, 2.0] {
                let credits =
                    Credits::build_scene(&mut Scene::new(), &mut fonts, &credits, scale, (width, height))
                        .unwrap();
                for waiting in [Waiting::No, Waiting::Start, Waiting::Ahead] {
                    let (words, stays) = status.notice(waiting, now).unwrap();
                    let mut hud = InFlightHud::new();
                    hud.set_scale_factor(scale);
                    hud.set_pavement_notice(Some(taxiways(crate::pavement::Missing::Unanswered)));
                    hud.set_data_notice(Some(words), stays);
                    let rects = hud.notice_rects(&mut fonts, width, height);
                    let what = format!("{width} x {height} at {scale}, {waiting:?}: {rects:?}, {credits:?}");
                    let [lower, upper] = rects[..] else { panic!("{what}") };
                    assert!(upper.y1 < lower.y0 && upper.x1 == lower.x1, "{what}");
                    for rect in [lower, upper] {
                        assert!(rect.x0 >= 0.0 && rect.y0 >= 0.0, "{what}");
                        assert!(rect.x1 <= f64::from(width) && rect.y1 <= f64::from(height), "{what}");
                        assert!(rect.intersect(credits).area() <= 0.0, "{what}");
                    }
                }
            }
        }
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
