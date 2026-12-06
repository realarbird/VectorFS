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
    /// When to ask again after a failure.
    retry_at: Option<Instant>,
    /// Whether the renderer holds a map.
    shown: bool,
}

impl SnowMaps {
    /// Maps fetched over HTTPS and kept under `cache_root` (the app's `VFS_CACHE`) when it is set.
    pub fn new(cache_root: Option<PathBuf>) -> Self {
        let (asks, asked) = channel::<Ask>();
        let (reply, replies) = channel();
        std::thread::Builder::new()
            .name("snow maps".into())
            .spawn(move || serve(SnowSource::new(cache_root), &asked, &reply))
            .expect("spawn the snow map thread");
        Self { asks, replies, settled: None, waiting: false, retry_at: None, shown: false }
    }

    /// What the renderer's snow map should change to (`Renderer::set_snow_map`), if anything, for
    /// the snow of `date` (none: the weather's alone) round `lat`, `lon` (radians), the aircraft.
    /// Call it every frame: it asks for a window when the date changes or the aircraft has flown
    /// [`RECENTRE_M`] from the last one's centre, and hands over each that arrives.
    pub fn update(&mut self, date: Option<NaiveDate>, lat: f64, lon: f64) -> Option<Option<SnowGrid>> {
        let mut change = None;
        while let Ok((ask, reply)) = self.replies.try_recv() {
            self.waiting = false;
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
                    self.retry_at = None;
                    self.shown = window.is_some();
                    change = Some(window.map(grid));
                }
                Err(error) => {
                    log::warn!(
                        "snow map for {}: {error}; trying again in {} minutes",
                        ask.date,
                        RETRY.as_secs() / 60
                    );
                    self.retry_at = Some(Instant::now() + RETRY);
                }
            }
        }
        let Some(date) = date.filter(|_| lat.is_finite() && lon.is_finite()) else {
            self.settled = None;
            if std::mem::take(&mut self.shown) {
                change = Some(None);
            }
            return change;
        };
        let ask = Ask { date, lat, lon };
        let current = self
            .settled
            .is_some_and(|settled| settled.date == date && settled.at().distance(ask.at()) < RECENTRE_M);
        let due = self.retry_at.is_none_or(|at| Instant::now() >= at);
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
