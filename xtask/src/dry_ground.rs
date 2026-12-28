//! `cargo xtask dry-ground [--from DIR] [--check]`: the map of dry ground at or below the sea's level near
//! the airports (docs/design/m8-below-sea-level.md), made from the airport database, the app's own elevation
//! and ESA WorldCover. It writes `dry-ground.bin` and its manifest, or with `--check` compares them with the
//! ones there. The land cover is kept in and read from `DIR`, laid out as the app's cache; the elevation, some
//! 55,000 tiles, is fetched each time and not kept.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use vfs_world::airports::{Airport, airports, metres_per_radian};
use vfs_world::catalogue::catalogue;
use vfs_world::dry_ground::{self, CELLS, DryGround, DryTile};
use vfs_world::geoid::Geoid;
use vfs_world::landcover::{self, LandCoverTile, WorldCover};
use vfs_world::stream::{ElevationStream, TERRARIUM_URL};
use vfs_world::surface::SurfaceSnapshot;
use vfs_world::tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey, inverse_mercator_v};

use crate::airports::{geoid, put, read};
use crate::package::sha256;
use crate::root;

/// The most the map may add to the app.
const MOST_BYTES: usize = 2_000_000;
/// How far from a runway it reaches, metres.
const REACH: f64 = 3_000.0;
/// The airports it's made round: those whose lowest runway end is at most so high over the sea, metres.
const HIGHEST: f64 = 30.0;
/// The cells a tile has to have that are dry, low and in reach.
const FEWEST: usize = 50;
/// The typed-in airports whose ground stays as it was, identities too. Haneda's doesn't.
const LEFT_OUT: [&str; 5] = ["KBOS", "KJFK", "KLAX", "EGLL", "KJAC"];
/// Elevation tiles to a stream, and streams at once.
const BATCH: usize = 96;
const AT_ONCE: usize = 10;
/// What the app says of an elevation tile it refuses for having none.
const NO_GROUND: &str = "no ground in the tile";

fn folder() -> PathBuf {
    root().join("crates/vfs-world/data/dry-ground")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut from, mut check) = (None, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--from" => from = Some(PathBuf::from(rest.next().ok_or("--from needs a path")?)),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let six = airports();
    let whole: Vec<Airport> = catalogue()
        .entries()
        .filter_map(|e| e.airport())
        .filter(|a| !a.runways.is_empty() && !six.iter().any(|b| b.icao == a.icao))
        .chain(six.iter().filter(|a| !LEFT_OUT.contains(&a.icao.as_str())).cloned())
        .filter(|a| lowest(a) <= HIGHEST)
        .collect();
    let runways: Vec<Line> = whole.iter().flat_map(Line::of).collect();
    let near = near(&runways);
    let kept_as_they_were = left_out(&six);
    let wanted: Vec<_> = near.into_iter().filter(|(key, _)| !kept_as_they_were.contains(key)).collect();
    println!("{} airports, {} runways, {} tiles", whole.len(), runways.len(), wanted.len());
    let Found { dry: tiles, refused } = survey(&wanted, &runways, &Arc::new(geoid()?), from.as_deref())?;
    let bytes = DryGround::encode(&tiles);
    if bytes.len() > MOST_BYTES {
        return Err(format!("the map is {} bytes, over its {MOST_BYTES}", bytes.len()));
    }
    let value = json!({
        "design": "docs/design/m8-below-sea-level.md",
        "sources": [
            { "name": "ESA WorldCover 10 m 2021 v200", "url": landcover::URL, "license": "CC BY 4.0",
              "credit": landcover::ATTRIBUTION },
            { "name": "Terrarium elevation, corrected as the app corrects it, for which tiles have low ground",
              "url": TERRARIUM_URL },
        ],
        "airports.bin it's made round": {
            "sha256": sha256(&read(&root().join("crates/vfs-world/data/airports/airports.bin"))?),
        },
        "dry-ground.bin": { "sha256": sha256(&bytes), "bytes": bytes.len() },
        "airports": whole.len(),
        "elevation tiles read": wanted.len(),
        "of them with no ground, which the app refuses": refused.iter().map(|key| key.name()).collect::<Vec<_>>(),
        "tiles": tiles.len(),
        "dry cells": tiles.iter().map(|(_, tile)| tile.count()).sum::<usize>(),
    });
    let manifest = serde_json::to_string_pretty(&value).expect("a manifest is JSON") + "\n";
    put(&folder().join("dry-ground.bin"), &bytes, check)?;
    put(&folder().join("manifest.json"), manifest.as_bytes(), check)
}

/// The lowest of an airport's runway ends, metres over the sea.
fn lowest(a: &Airport) -> f64 {
    a.runways.iter().flat_map(|r| [r.elevation, r.end_elevation]).fold(f64::INFINITY, f64::min)
}

/// A runway's centerline, on a plane of metres round its first end.
struct Line {
    lat: f64,
    lon: f64,
    /// Metres to a radian, north and east.
    scale: [f64; 2],
    /// Its other end, metres north and east.
    end: [f64; 2],
}

impl Line {
    fn of(a: &Airport) -> impl Iterator<Item = Self> {
        a.runways.iter().map(|r| {
            let scale = metres_per_radian(r.lat);
            let end = [(r.end_lat - r.lat) * scale[0], round(r.end_lon - r.lon) * scale[1]];
            Self { lat: r.lat, lon: r.lon, scale, end }
        })
    }

    /// How far a place is from it, metres.
    fn off(&self, [lat, lon]: [f64; 2]) -> f64 {
        let at = [(lat - self.lat) * self.scale[0], round(lon - self.lon) * self.scale[1]];
        let whole = self.end[0] * self.end[0] + self.end[1] * self.end[1];
        let along = ((at[0] * self.end[0] + at[1] * self.end[1]) / whole.max(1.0)).clamp(0.0, 1.0);
        (at[0] - along * self.end[0]).hypot(at[1] - along * self.end[1])
    }

    /// The contact tiles over the box that reaches `REACH` round it.
    fn tiles(&self) -> Vec<TileKey> {
        let n = 1_u32 << CONTACT_ZOOM;
        let bounds = |axis: usize| [self.end[axis].min(0.0) - REACH, self.end[axis].max(0.0) + REACH];
        let ([south, north], [west, east]) = (bounds(0), bounds(1));
        let corner = |up: f64, right: f64| {
            let place = [self.lat + up / self.scale[0], self.lon + right / self.scale[1]];
            TileKey::at(place[0], place[1], CONTACT_ZOOM).expect("a runway's surroundings are on the map")
        };
        let (first, last) = (corner(north, west), corner(south, east));
        let across = (last.x + n - first.x) % n;
        let columns = (0..=across).map(|i| (first.x + i) % n);
        columns.flat_map(|x| (first.y..=last.y).map(move |y| TileKey { z: CONTACT_ZOOM, x, y })).collect()
    }
}

/// A difference of longitudes the short way round.
fn round(lon: f64) -> f64 {
    (lon + PI).rem_euclid(2.0 * PI) - PI
}

/// The place `right` and `down` of a tile's width from its north-west corner, radians.
fn place(key: TileKey, right: f64, down: f64) -> [f64; 2] {
    let n = f64::from(1_u32 << key.z);
    let lat = inverse_mercator_v((f64::from(key.y) + down) / n);
    [lat, ((f64::from(key.x) + right) / n * 2.0 - 1.0) * PI]
}

/// The tiles with ground within `REACH` of a runway, and which runways' it is. A tile is looked at every
/// sixteenth of its width, some 150 m.
fn near(runways: &[Line]) -> BTreeMap<TileKey, Vec<usize>> {
    let mut near: BTreeMap<TileKey, Vec<usize>> = BTreeMap::new();
    for (i, line) in runways.iter().enumerate() {
        for key in line.tiles() {
            let sixteenths = || (0..=16).map(|i| f64::from(i) / 16.0);
            if sixteenths().any(|x| sixteenths().any(|y| line.off(place(key, x, y)) <= REACH)) {
                near.entry(key).or_default().push(i);
            }
        }
    }
    near
}

/// The tiles that a surface's identity has within `REACH` of the airports left out: theirs and those round them.
fn left_out(six: &[Airport]) -> BTreeSet<TileKey> {
    let left: Vec<Line> =
        six.iter().filter(|a| LEFT_OUT.contains(&a.icao.as_str())).flat_map(Line::of).collect();
    near(&left).into_keys().flat_map(|key| key.neighbours().chain([key]).collect::<Vec<_>>()).collect()
}

/// What the survey found, each in order.
#[derive(Default)]
struct Found {
    /// The tiles worth keeping.
    dry: Vec<(TileKey, DryTile)>,
    /// Those the app has no elevation for.
    refused: Vec<TileKey>,
}

fn survey(
    wanted: &[(TileKey, Vec<usize>)],
    runways: &[Line],
    geoid: &Arc<Geoid>,
    from: Option<&Path>,
) -> Result<Found, String> {
    let cover = WorldCover::new(from.map(Path::to_owned));
    let batches: Vec<_> = wanted.chunks(BATCH).collect();
    let (next, found) = (AtomicUsize::new(0), Mutex::new(Found::default()));
    let work = || -> Result<(), String> {
        while let Some(batch) = batches.get(next.fetch_add(1, Ordering::Relaxed)) {
            let keys: Vec<_> = batch.iter().map(|(key, _)| *key).collect();
            let elevation = elevation(&keys, geoid)?;
            let mut covers: HashMap<TileKey, LandCoverTile> = HashMap::new();
            for ((key, over), tile) in batch.iter().zip(&elevation) {
                let Some(tile) = tile else {
                    found.lock().expect("no worker panicked").refused.push(*key);
                    continue;
                };
                if !tile.heights().iter().any(|h| *h <= 0.0) {
                    continue;
                }
                for over_it in dry_ground::covers_of(*key) {
                    if let Entry::Vacant(new) = covers.entry(over_it) {
                        new.insert(again(|| landcover::build_tile(over_it, &cover))?);
                    }
                }
                let dry = DryTile::from_cover(*key, &covers).expect("the cover's tiles over it");
                if low_and_dry(*key, tile, &dry, over.iter().map(|i| &runways[*i])) >= FEWEST {
                    found.lock().expect("no worker panicked").dry.push((*key, dry));
                }
            }
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..AT_ONCE).map(|_| scope.spawn(work)).collect();
        workers.into_iter().try_for_each(|w| w.join().expect("a worker doesn't panic"))
    })?;
    let mut found = found.into_inner().expect("no worker panicked");
    found.dry.sort_by_key(|(key, _)| (key.x, key.y));
    found.refused.sort_unstable();
    Ok(found)
}

/// How many of a tile's cells are dry, have ground at or below the sea's level, and lie in reach of `runways`.
fn low_and_dry<'a>(
    key: TileKey,
    tile: &TerrainTile,
    dry: &DryTile,
    runways: impl Iterator<Item = &'a Line> + Clone,
) -> usize {
    let low = |column: usize, row: usize| {
        let pixels = [(0, 0), (1, 0), (0, 1), (1, 1)];
        pixels.iter().any(|(x, y)| tile.heights()[(2 * row + y) * TILE_SIZE + 2 * column + x] <= 0.0)
    };
    let middle = |cell: usize| (cell as f64 + 0.5) / CELLS as f64;
    let in_reach = |column: usize, row: usize| {
        let at = place(key, middle(column), middle(row));
        runways.clone().any(|line| line.off(at) <= REACH)
    };
    (0..CELLS)
        .flat_map(|row| (0..CELLS).map(move |column| (column, row)))
        .filter(|&(column, row)| dry.dry(column, row) && low(column, row) && in_reach(column, row))
        .count()
}

/// The tiles' elevation as the app has it, each by itself where they don't all come. None for one the app
/// refuses, since it has no ground: the wheels never meet it.
fn elevation(keys: &[TileKey], geoid: &Arc<Geoid>) -> Result<Vec<Option<Arc<TerrainTile>>>, String> {
    let mut stream = ElevationStream::new(SurfaceSnapshot::new(geoid.clone()), None, None);
    // Together for a minute, and one alone for ten, with the stream's own waits after a failure.
    for _ in 0..if keys.len() > 1 { 6_000 } else { 60_000 } {
        stream.want(keys.iter().map(|key| (*key, 1.0)));
        stream.pump();
        let have = stream.terrain().snapshot();
        if keys.iter().all(|key| have.tiles().contains_key(key)) {
            return Ok(keys.iter().map(|key| have.tiles().get(key).cloned()).collect());
        }
        if keys.len() == 1 && stream.failing().1.is_some_and(|why| why.contains(NO_GROUND)) {
            return Ok(vec![None]);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    if let [key] = keys {
        return Err(format!("elevation {} didn't come: {:?}", key.name(), stream.failing().1));
    }
    let have = stream.terrain().snapshot();
    let alone = |key: &TileKey| match have.tiles().get(key) {
        Some(tile) => Ok(Some(tile.clone())),
        None => Ok(elevation(&[*key], geoid)?.remove(0)),
    };
    keys.iter().map(alone).collect()
}

/// Tries five times, for what comes over the network.
fn again<T, E: std::fmt::Display>(get: impl Fn() -> Result<T, E>) -> Result<T, String> {
    let mut failed = String::new();
    for wait in [0, 1, 4, 10, 30] {
        std::thread::sleep(Duration::from_secs(wait));
        match get() {
            Ok(got) => return Ok(got),
            Err(e) => failed = e.to_string(),
        }
    }
    Err(failed)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// Its manifest names the map as it is, and the airports it's made round as they are.
    #[test]
    fn the_committed_map_is_the_one_its_manifest_names() {
        let manifest: Value =
            serde_json::from_slice(&read(&folder().join("manifest.json")).unwrap()).unwrap();
        let airports = root().join("crates/vfs-world/data/airports/airports.bin");
        for (path, name) in
            [(folder().join("dry-ground.bin"), "dry-ground.bin"), (airports, "airports.bin it's made round")]
        {
            assert_eq!(manifest[name]["sha256"], sha256(&read(&path).unwrap()), "{name}");
        }
    }
}
