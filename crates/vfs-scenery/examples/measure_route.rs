//! buildings-along-the-route.md, gate 18: a real `VectorStream` driven through `RouteWindow` in
//! real time, flying straight from an airport, as the application drives it. Online: it asks
//! OpenFreeMap for some 900 tiles an hour, so it runs once, with an empty cache.
//!
//!     VFS_CACHE=<an empty folder> cargo run --release -p vfs-scenery --example measure_route -- KJAC 110 60 90
//!
//! The arguments are the airport, the ground speed in knots, the minutes and the track in degrees.
//! It passes if every look-ahead tile that triggered a move arrived before the aircraft reached it,
//! and the hour's budget never held more than 1,000 requests or 40,000,000 bytes. Tiles, bytes, the
//! seconds the budget was full, and the moves are reported.
use std::{
    collections::BTreeMap,
    error::Error,
    f64::consts::{PI, TAU},
    path::PathBuf,
    time::{Duration, Instant},
};
use vfs_core::geodesy::WGS84_A;
use vfs_world::{
    airports::find_airport,
    tiles::{TileKey, inverse_mercator_v, mercator_u, mercator_v},
    vector::{
        FAR_SEA_ZOOM, MAX_INPUT_BYTES, RouteWindow, TileOrigin, VECTOR_ZOOM, VectorConfig, VectorRegion,
        VectorStream, hour_spent,
    },
};

/// Gate 18's bounds: what the question to OpenFreeMap described.
const HOURLY_REQUESTS: usize = 1_000;
const HOURLY_BYTES: u64 = 40_000_000;

struct Move {
    at: Duration,
    centre: TileKey,
    /// The look-ahead point's tile that left the region.
    look: TileKey,
    new: usize,
    /// When the aircraft reached `look`, and whether the tile had arrived by then.
    reached: Option<(Duration, bool)>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let icao = args.next().unwrap_or_else(|| "KJAC".into());
    let knots: f64 = args.next().map_or(Ok(110.0), |a| a.parse())?;
    let minutes: f64 = args.next().map_or(Ok(60.0), |a| a.parse())?;
    let track = args.next().map_or(Ok(90.0), |a| a.parse::<f64>())?.to_radians();
    let airport = find_airport(&icao).ok_or("unknown airport")?;
    let root = PathBuf::from(std::env::var_os("VFS_CACHE").ok_or("set VFS_CACHE to an empty folder")?);
    if std::fs::read_dir(&root).is_ok_and(|mut d| d.next().is_some()) {
        eprintln!("warning: {} isn't empty; gate 18 starts with an empty cache", root.display());
    }
    let speed = knots * 1852.0 / 3600.0;
    let n = f64::from(1_u32 << VECTOR_ZOOM);
    let (mut x, mut y) = (mercator_u(airport.lon) * n, mercator_v(airport.lat) * n);
    let geodetic = |x: f64, y: f64| (inverse_mercator_v(y / n), x / n * TAU - PI);
    let mut region = VectorRegion::around_with_far_sea(TileKey::at(airport.lat, airport.lon, VECTOR_ZOOM)?)?;
    let mut stream = VectorStream::new(VectorConfig::public(root.clone(), region.clone())?)?;
    println!(
        "{icao}: {knots} kt on {:.0}° for {minutes} min, {} tiles to start",
        track.to_degrees(),
        region.keys().len()
    );

    let begun = Instant::now();
    let length = Duration::from_secs_f64(minutes * 60.0);
    let (mut last, mut sampled) = (begun, begun);
    let mut arrived: BTreeMap<TileKey, Duration> = BTreeMap::new();
    let mut origins: BTreeMap<&str, usize> = BTreeMap::new();
    let mut failed: BTreeMap<TileKey, String> = BTreeMap::new();
    let mut moves: Vec<Move> = Vec::new();
    let (mut peak, mut full_seconds, mut errors) = ((0_usize, 0_u64), 0_usize, 0_usize);
    while begun.elapsed() < length {
        let now = Instant::now();
        let widths = speed * now.duration_since(last).as_secs_f64() / tile_metres(geodetic(x, y).0, n);
        last = now;
        x += widths * track.sin();
        y -= widths * track.cos();
        let (lat, lon) = geodetic(x, y);
        let at = begun.elapsed();
        if let Some(centre) = RouteWindow::moved(&region, lat, lon, track, speed) {
            let look =
                RouteWindow::ahead(lat, lon, track, speed, RouteWindow::LOOK_AHEAD).ok_or("position")?;
            let next = VectorRegion::route(centre)?;
            let new = next.keys().difference(region.keys()).count();
            stream.move_region(next.clone());
            region = next;
            println!("{:7.1} s: area moved to {} ({new} tiles new)", at.as_secs_f64(), centre.name());
            moves.push(Move { at, centre, look, new, reached: None });
        }
        let here = TileKey::at(lat, lon, VECTOR_ZOOM)?;
        stream.want(region.keys().iter().map(|&key| (key, -tiles_apart(here, key))));
        for arrival in stream.poll() {
            match &arrival.result {
                Ok(_) => {
                    arrived.entry(arrival.key).or_insert(at);
                    let origin = match arrival.origin {
                        Some(TileOrigin::Network | TileOrigin::NetworkNoStore) => "network",
                        Some(TileOrigin::Cache { .. }) => "cache",
                        _ => "other",
                    };
                    *origins.entry(origin).or_default() += 1;
                }
                Err(error) => {
                    failed.insert(arrival.key, error.to_string());
                }
            }
        }
        for m in moves.iter_mut().filter(|m| m.reached.is_none() && m.look == here) {
            let in_time = arrived.get(&m.look).is_some_and(|t| *t <= at);
            m.reached = Some((at, in_time));
            if !in_time {
                println!("{:7.1} s: reached {} before it arrived", at.as_secs_f64(), m.look.name());
            }
        }
        if now.duration_since(sampled) >= Duration::from_secs(1) {
            sampled = now;
            match hour_spent(&root) {
                Ok(spent) => {
                    peak = (peak.0.max(spent.0), peak.1.max(spent.1));
                    if spent.0 >= HOURLY_REQUESTS || spent.1 + MAX_INPUT_BYTES > HOURLY_BYTES {
                        full_seconds += 1;
                    }
                }
                Err(error) => {
                    errors += 1;
                    eprintln!("journal: {error}");
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let status = stream.status();
    stream.shutdown();
    let end = hour_spent(&root)?;
    peak = (peak.0.max(end.0), peak.1.max(end.1));

    let reached: Vec<&Move> = moves.iter().filter(|m| m.reached.is_some()).collect();
    let late = reached.iter().filter(|m| m.reached.is_some_and(|(_, ok)| !ok)).count();
    let lead: Vec<f64> = reached
        .iter()
        .filter_map(|m| Some(m.reached?.0.as_secs_f64() - arrived.get(&m.look)?.as_secs_f64()))
        .collect();
    println!(
        "moves: {} ({} tiles new); look-ahead tiles reached: {}, late: {late}",
        moves.len(),
        moves.iter().map(|m| m.new).sum::<usize>(),
        reached.len()
    );
    if let (Some(first), Some(last)) = (moves.first(), moves.last()) {
        println!(
            "first move at {:.1} s to {}, last at {:.1} s to {}",
            first.at.as_secs_f64(),
            first.centre.name(),
            last.at.as_secs_f64(),
            last.centre.name()
        );
    }
    if !lead.is_empty() {
        let least = lead.iter().copied().fold(f64::INFINITY, f64::min);
        println!("a look-ahead tile arrived at least {least:.1} s before the aircraft reached it");
    }
    println!("tiles arrived: {} ({origins:?}); failed: {}", arrived.len(), failed.len());
    for (key, error) in failed.iter().take(10) {
        println!("  failed {}: {error}", key.name());
    }
    println!(
        "hour's budget: at most {} requests and {} bytes; {} at the end; full for {full_seconds} s; {errors} journal reads failed",
        peak.0, peak.1, end.0
    );
    println!("stream at the end: {status:?}");
    let pass = late == 0 && peak.0 <= HOURLY_REQUESTS && peak.1 <= HOURLY_BYTES && errors == 0;
    println!("gate 18: {}", if pass { "passed" } else { "FAILED" });
    std::process::exit(if pass { 0 } else { 1 });
}

/// A z14 tile's width at `lat`, in metres, on the sphere Web Mercator draws.
fn tile_metres(lat: f64, n: f64) -> f64 {
    TAU * WGS84_A * lat.cos() / n
}

/// Distance between two tiles' middles in z14 tile widths, X wrapping at the dateline, as the
/// application ranks them (vfs-app's scenery.rs).
fn tiles_apart(a: TileKey, b: TileKey) -> f32 {
    debug_assert!(b.z >= FAR_SEA_ZOOM);
    let middle = |k: TileKey| {
        let n = f64::from(1_u32 << k.z);
        ((f64::from(k.x) + 0.5) / n, (f64::from(k.y) + 0.5) / n)
    };
    let ((ax, ay), (bx, by)) = (middle(a), middle(b));
    let dx = (ax - bx).rem_euclid(1.0);
    (dx.min(1.0 - dx).hypot(ay - by) * f64::from(1_u32 << VECTOR_ZOOM)) as f32
}
