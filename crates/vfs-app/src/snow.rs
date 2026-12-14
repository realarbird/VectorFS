//! The day's snow on the ground round the aircraft (docs/design/snow.md): NOAA's daily snow map
//! (vfs-world's `snow`), fetched and cut to a window on a thread of its own so the window never
//! waits on the network or the decode, and handed to the renderer as a [`SnowGrid`].

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use vfs_core::geodesy::to_ecef;
use vfs_render::SnowGrid;
use vfs_render::glam::DVec3;
use vfs_world::snow::{SnowMap, SnowSource, SnowWindow};

/// The window's side, cells, and each cell's, metres: 1 024 km square at the map's own 1 km, a
/// 1 MiB texture.
pub const WINDOW_CELLS: usize = 1_024;
pub const CELL_M: f64 = 1_000.0;
/// How far the aircraft flies from the window's centre before the window is cut again round it,
/// metres: it then still has 312 km of map ahead of it, past the horizon up to about 7.6 km
/// (Antigravity's review).
pub const RECENTRE_M: f64 = 200_000.0;
/// How long after a failed fetch to try again.
const RETRY: Duration = Duration::from_secs(600);

/// A window the app asks for: the map for `date`, round `lat`, `lon` (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    date: NaiveDate,
    lat: f64,
    lon: f64,
}

impl Ask {
    fn at(&self) -> DVec3 {
        DVec3::from(to_ecef(self.lat, self.lon, 0.0))
    }
}

type Reply = (Ask, Result<Option<SnowWindow>, String>);

/// Keeps the renderer's snow map that of the date asked for, round the aircraft.
pub struct SnowMaps {
    asks: Sender<Ask>,
    replies: Receiver<Reply>,
    /// The ask whose answer is in place (a window, or none to be had).
    settled: Option<Ask>,
    /// Whether an ask is out.
    waiting: bool,
    /// The date whose fetch failed, and when to ask for it again.
    retry: Option<(NaiveDate, Instant)>,
    /// Whether the renderer holds a map.
    shown: bool,
}

impl SnowMaps {
    /// Maps fetched over HTTPS and kept under `cache_root` (the app's cache, `crate::locations`)
    /// when there is one.
    pub fn new(cache_root: Option<PathBuf>) -> Self {
        let (asks, asked) = channel::<Ask>();
        let (reply, replies) = channel();
        std::thread::Builder::new()
            .name("snow maps".into())
            .spawn(move || serve(SnowSource::new(cache_root), &asked, &reply))
            .expect("spawn the snow map thread");
        Self::with(asks, replies)
    }

    /// Asking on `asks` and answered on `replies`.
    fn with(asks: Sender<Ask>, replies: Receiver<Reply>) -> Self {
        Self { asks, replies, settled: None, waiting: false, retry: None, shown: false }
    }

    /// What the renderer's snow map should change to (`Renderer::set_snow_map`), if anything, for
    /// the snow of `date` (none: the weather's alone) round `lat`, `lon` (radians), the aircraft.
    /// Call it every frame: it asks for a window when the date changes or the aircraft has flown
    /// [`RECENTRE_M`] from the last one's centre, and hands over each that arrives for `date`;
    /// one for a date since left is dropped. After a failed fetch it asks for that date again
    /// after [`RETRY`], and for any other at once.
    pub fn update(&mut self, date: Option<NaiveDate>, lat: f64, lon: f64) -> Option<Option<SnowGrid>> {
        let date = date.filter(|_| lat.is_finite() && lon.is_finite());
        let mut change = None;
        while let Ok((ask, reply)) = self.replies.try_recv() {
            self.waiting = false;
            if Some(ask.date) != date {
                continue;
            }
            match reply {
                Ok(window) => {
                    match &window {
                        Some(window) => log::info!(
                            "snow map for {} (the map of {}): {:.0}% of the window under snow",
                            ask.date,
                            window.date,
                            100.0 * window.snowy_share()
                        ),
                        None => log::info!("no snow map for {} here: snow from the weather alone", ask.date),
                    }
                    self.settled = Some(ask);
                    self.retry = None;
                    self.shown = window.is_some();
                    change = Some(window.map(grid));
                }
                Err(error) => {
                    log::warn!(
                        "snow map for {}: {error}; trying again in {} minutes",
                        ask.date,
                        RETRY.as_secs() / 60
                    );
                    self.retry = Some((ask.date, Instant::now() + RETRY));
                }
            }
        }
        let Some(date) = date else {
            self.settled = None;
            self.retry = None;
            if std::mem::take(&mut self.shown) {
                change = Some(None);
            }
            return change;
        };
        let ask = Ask { date, lat, lon };
        let current = self
            .settled
            .is_some_and(|settled| settled.date == date && settled.at().distance(ask.at()) < RECENTRE_M);
        let due = self.retry.is_none_or(|(failed, at)| failed != date || Instant::now() >= at);
        if !current && !self.waiting && due && self.asks.send(ask).is_ok() {
            self.waiting = true;
        }
        change
    }
}

/// The window for one ask, blocking: the map for its date (from the last one kept when it is the
/// same date's), cut round its place.
pub fn window(
    source: &SnowSource,
    kept: &mut Option<(NaiveDate, Option<SnowMap>)>,
    date: NaiveDate,
    lat: f64,
    lon: f64,
) -> Result<Option<SnowWindow>, String> {
    if kept.as_ref().is_none_or(|(asked, _)| *asked != date) {
        *kept = Some((date, source.map_for(date).map_err(|error| error.to_string())?));
    }
    let Some((_, Some(map))) = kept else { return Ok(None) };
    map.window(lat, lon, WINDOW_CELLS, CELL_M).map_err(|error| error.to_string())
}

/// Answers asks until the app goes, the latest first when several wait.
fn serve(source: SnowSource, asked: &Receiver<Ask>, reply: &Sender<Reply>) {
    let mut kept = None;
    while let Ok(mut ask) = asked.recv() {
        while let Ok(later) = asked.try_recv() {
            ask = later;
        }
        let result = window(&source, &mut kept, ask.date, ask.lat, ask.lon);
        if reply.send((ask, result)).is_err() {
            return;
        }
    }
}

/// The renderer's grid for a window.
pub fn grid(window: SnowWindow) -> SnowGrid {
    SnowGrid {
        anchor: DVec3::from(window.anchor),
        east: DVec3::from(window.east),
        north: DVec3::from(window.north),
        cell_m: window.cell_m,
        size: window.size,
        cells: window.cells,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, d).unwrap()
    }

    /// A window for `date` with all its cells under snow.
    fn snowy(date: NaiveDate) -> SnowWindow {
        SnowWindow {
            date,
            anchor: [6_378_137.0, 0.0, 0.0],
            east: [0.0, 1.0, 0.0],
            north: [0.0, 0.0, 1.0],
            cell_m: CELL_M,
            size: 2,
            cells: vec![255; 4],
        }
    }

    /// The maps with no thread behind them: what they ask for, and a way to answer.
    fn maps() -> (SnowMaps, Receiver<Ask>, Sender<Reply>) {
        let (asks, asked) = channel();
        let (reply, replies) = channel();
        (SnowMaps::with(asks, replies), asked, reply)
    }

    const AT: (f64, f64) = (0.76, -1.93);

    #[test]
    fn a_failed_fetch_holds_back_only_its_own_date() {
        let (mut maps, asked, reply) = maps();
        assert!(maps.update(Some(day(5)), AT.0, AT.1).is_none());
        let first = asked.try_recv().expect("asked for the 5th");
        reply.send((first, Err("offline".into()))).unwrap();
        assert!(maps.update(Some(day(5)), AT.0, AT.1).is_none());
        assert!(asked.try_recv().is_err(), "the 5th waits out its retry");
        // Another date asks at once.
        maps.update(Some(day(6)), AT.0, AT.1);
        let second = asked.try_recv().expect("asked for the 6th");
        assert_eq!(second.date, day(6));
        reply.send((second, Err("offline".into()))).unwrap();
        maps.update(Some(day(6)), AT.0, AT.1);
        assert!(asked.try_recv().is_err());
        // A season without a date and back: asks again at once.
        maps.update(None, AT.0, AT.1);
        maps.update(Some(day(6)), AT.0, AT.1);
        assert_eq!(asked.try_recv().map(|a| a.date), Ok(day(6)));
    }

    #[test]
    fn an_answer_for_a_date_since_left_is_dropped() {
        let (mut maps, asked, reply) = maps();
        maps.update(Some(day(5)), AT.0, AT.1);
        let first = asked.try_recv().unwrap();
        // The date moves on while the 5th's map is out.
        assert!(maps.update(Some(day(6)), AT.0, AT.1).is_none());
        assert!(asked.try_recv().is_err(), "one ask out at a time");
        reply.send((first, Ok(Some(snowy(day(5)))))).unwrap();
        assert!(maps.update(Some(day(6)), AT.0, AT.1).is_none(), "the 5th's map is never shown");
        let second = asked.try_recv().expect("then asks for the 6th");
        assert_eq!(second.date, day(6));
        reply.send((second, Ok(Some(snowy(day(6)))))).unwrap();
        let grid = maps.update(Some(day(6)), AT.0, AT.1).flatten().expect("the 6th's map");
        assert_eq!(grid.cells, vec![255; 4]);
        // Its map is taken away with the date.
        assert!(maps.update(None, AT.0, AT.1).is_some_and(|c| c.is_none()));
    }
}
