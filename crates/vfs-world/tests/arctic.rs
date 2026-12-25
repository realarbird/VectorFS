//! Gates 4, 5 and 6 of docs/design/m8-arctic-terrain.md, on the real tiles. They fetch some 5,000
//! the first time, into `.cache/arctic-gates` at the workspace's root, and read them there after.
//!
//! `cargo test --release -p vfs-world --test arctic -- --ignored --nocapture --test-threads 1`
//!
//! `fixtures/arctic.tsv` lists the runways, tiles and places. Its runways are the FAA's and
//! OurAirports' whose zoom 12 tiles name ArcticDEM and whose elevations are stated at both ends. Its
//! tiles, pairs and places were drawn by the SHA-256 of their names.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use vfs_core::math::DEG;
use vfs_core::types::TerrainSampler;
use vfs_world::SurfaceSnapshot;
use vfs_world::geoid::Geoid;
use vfs_world::stream::{ElevationStream, tile_path};
use vfs_world::tiles::{TILE_SIZE, TerrainTile, TileKey};

const N: usize = TILE_SIZE;

/// The fixture's rows of one kind, without the kind.
fn rows(kind: &str) -> Vec<Vec<&'static str>> {
    let rows = include_str!("fixtures/arctic.tsv").lines().map(|line| line.split('\t').collect::<Vec<_>>());
    rows.filter(|row| row[0] == kind).map(|row| row[1..].to_vec()).collect()
}

fn key(name: &str) -> TileKey {
    let part: Vec<u32> = name.split('/').map(|n| n.parse().unwrap()).collect();
    TileKey::new(part[0] as u8, part[1], part[2]).unwrap()
}

fn cache() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache/arctic-gates"))
}

/// The ground as the app has it, and as its tiles were read before.
struct Grounds {
    now: SurfaceSnapshot,
    before: SurfaceSnapshot,
}

impl Grounds {
    /// Of `keys`, less those the server hasn't got. `pinned` is the SHA-256 of all they came from.
    fn new(keys: impl IntoIterator<Item = TileKey>, pinned: &str) -> Self {
        let geoid = Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap();
        let mut before = SurfaceSnapshot::new(Arc::new(geoid));
        let mut stream = ElevationStream::new(before.clone(), Some(cache()), None);
        let keys: HashSet<TileKey> = keys.into_iter().collect();
        let (began, mut left) = (Instant::now(), keys.len());
        while stream.want(keys.iter().map(|key| (*key, 1.0))) > 0 || stream.failing().0 > 0 {
            stream.pump();
            let resident = stream.terrain().snapshot().tiles().len();
            if keys.len() - resident + 500 <= left {
                left = keys.len() - resident;
                println!("{left} tiles to come after {:.0?}", began.elapsed());
            }
            let (failing, why) = stream.failing();
            assert!(began.elapsed() < Duration::from_secs(1_500), "{failing} tiles don't come: {why:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = (*stream.terrain().snapshot()).clone();
        let mut from = Sha256::new();
        let mut sorted: Vec<TileKey> = keys.into_iter().collect();
        sorted.sort();
        for key in sorted {
            let path = cache().join("terrarium").join(tile_path(key));
            let bytes = std::fs::read(&path).unwrap();
            from.update(key.name());
            from.update(Sha256::digest(&bytes));
            before.insert_tile(Arc::new(TerrainTile::from_png_mended(key, &bytes).unwrap())).unwrap();
        }
        let from = format!("{:x}", from.finalize());
        assert!(pinned.is_empty() || from == pinned, "the server's tiles aren't those this was measured on");
        Self { now, before }
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// The geoid's height in the middle of a tile, or between two.
fn undulation(surface: &SurfaceSnapshot, a: TileKey, b: TileKey) -> f64 {
    let n = f64::from(1_u32 << a.z);
    let middle = |a: u32, b: u32| (f64::from(a) + f64::from(b) + 1.0) / 2.0 / n;
    let lat = vfs_world::tiles::inverse_mercator_v(middle(a.y, b.y));
    surface.geoid(lat, (middle(a.x, b.x) * 2.0 - 1.0) * std::f64::consts::PI)
}

/// Whether a step is one of the geoid's height, to 2 m.
fn a_seam(step: f32, geoid: f64) -> bool {
    ((f64::from(step)).abs() - geoid.abs()).abs() < 2.0
}

/// The posts beside a seam.
fn by_a_seam(heights: &[f32], geoid: f64) -> Vec<bool> {
    let mut by = vec![false; N * N];
    for i in 0..N * N {
        for (inside, j) in [(i % N + 1 < N, i + 1), (i / N + 1 < N, i + N)] {
            if inside && a_seam(heights[j] - heights[i], geoid) {
                (by[i], by[j]) = (true, true);
            }
        }
    }
    by
}

/// The posts of `a` and `b` along the edge they share.
fn shared_edge(a: &TerrainTile, b: &TerrainTile) -> Vec<(f32, f32)> {
    let step = (i64::from(b.key.x) - i64::from(a.key.x), i64::from(b.key.y) - i64::from(a.key.y));
    let posts = |k: usize| match step {
        (1, 0) => (k * N + N - 1, k * N),
        (-1, 0) => (k * N, k * N + N - 1),
        (0, 1) => (N * N - N + k, k),
        (0, -1) => (k, N * N - N + k),
        _ => panic!("{} isn't beside {}", b.key.name(), a.key.name()),
    };
    (0..N).map(posts).map(|(i, j)| (a.heights()[i], b.heights()[j])).collect()
}

#[test]
#[ignore = "fetches some 700 tiles the first time"]
fn gate_4_the_seams_in_real_tiles_and_between_them() {
    let tiles: Vec<TileKey> = rows("tile").iter().map(|row| key(row[0])).collect();
    let pairs: Vec<_> = rows("pair").iter().map(|row| (row[0], key(row[1]), key(row[2]))).collect();
    let all = tiles.iter().copied().chain(pairs.iter().flat_map(|(_, a, b)| [*a, *b]));
    let grounds = Grounds::new(all, "f0550cc80e48d653f7c606db1b719b9a5714778852c8772355fe10647785ed1f");
    let (mut was, mut still, mut measured) = (0, 0, 0);
    for key in &tiles {
        let geoid = undulation(&grounds.now, *key, *key);
        if geoid.abs() <= 8.0 {
            continue;
        }
        let before = by_a_seam(grounds.before.tiles()[key].heights(), geoid);
        let now = by_a_seam(grounds.now.tiles()[key].heights(), geoid);
        was += before.iter().filter(|b| **b).count();
        let left = before.iter().zip(&now).filter(|(before, now)| **before && **now).count();
        if left > 20 {
            println!("  {}: {left} posts, the geoid at {geoid:.1} m", key.name());
        }
        still += left;
        measured += 1;
    }
    println!("inside {measured} of {} tiles: {still} of {was} posts by a seam still are", tiles.len());
    assert!(tiles.len() == 48 && was > 4_000 && still * 20 <= was);
    for kind in ["alone", "mixed"] {
        let (mut edges, mut was, mut now) = (0, 0, 0);
        for (_, a, b) in pairs.iter().filter(|pair| pair.0 == kind) {
            let geoid = undulation(&grounds.now, *a, *b);
            assert!(geoid.abs() > 8.0);
            let seams = |ground: &SurfaceSnapshot| {
                let edge = shared_edge(&ground.tiles()[a], &ground.tiles()[b]);
                edge.iter().filter(|(p, q)| a_seam(q - p, geoid)).count()
            };
            edges += 1;
            was += seams(&grounds.before);
            now += seams(&grounds.now);
        }
        println!("between {edges} pairs, {kind}: {now} of {} edge posts by a seam, {was} before", edges * N);
        assert!(edges == 24 && now * 20 <= edges * N);
    }
}

/// A runway of the fixture: its region, name, ends and stated elevations, metres.
struct Surveyed {
    region: &'static str,
    name: &'static str,
    ends: [[f64; 2]; 2],
    stated: [f64; 2],
}

impl Surveyed {
    fn all() -> Vec<Self> {
        let number = |text: &str| text.parse::<f64>().unwrap();
        rows("runway")
            .into_iter()
            .map(|r| Self {
                region: r[0],
                name: r[1],
                ends: [[number(r[2]), number(r[3])], [number(r[4]), number(r[5])]],
                stated: [number(r[6]), number(r[7])],
            })
            .collect()
    }

    /// Thirty-one places from one end to the other, degrees.
    fn along(&self) -> impl Iterator<Item = [f64; 2]> {
        let [a, b] = self.ends;
        (0..31).map(move |k| {
            let t = f64::from(k) / 30.0;
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
        })
    }

    /// How far a line fitted to the ground stands over the stated elevations, the ends' mean. The
    /// line follows most of the ground and not the few posts far off it, as the airports' does.
    fn off(&self, ground: &SurfaceSnapshot, zoom: u8) -> f64 {
        let heights: Vec<f64> = self
            .along()
            .map(|[lat, lon]| ground.resolved_msl(lat * DEG, lon * DEG, zoom).expect("its tile"))
            .collect();
        let mut line = [0.0; 2];
        let mut weights = vec![1.0; heights.len()];
        for _ in 0..25 {
            let [mut aa, mut ab, mut bb, mut ah, mut bh] = [0.0; 5];
            for (k, (h, w)) in heights.iter().zip(&weights).enumerate() {
                let t = k as f64 / 30.0;
                let s = 1.0 - t;
                (aa, ab, bb) = (aa + w * s * s, ab + w * s * t, bb + w * t * t);
                (ah, bh) = (ah + w * s * h, bh + w * t * h);
            }
            let over = aa * bb - ab * ab;
            line = [(ah * bb - bh * ab) / over, (bh * aa - ah * ab) / over];
            for (k, (h, w)) in heights.iter().zip(&mut weights).enumerate() {
                let t = k as f64 / 30.0;
                *w = 1.0 / (h - (1.0 - t) * line[0] - t * line[1]).abs().max(0.5);
            }
        }
        (line[0] - self.stated[0] + line[1] - self.stated[1]) / 2.0
    }
}

/// The tiles under a place at `zoom`, and those it's drawn between where it's by an edge.
fn under([lat, lon]: [f64; 2], zoom: u8) -> impl Iterator<Item = TileKey> {
    let turn = 360.0 / f64::from(1_u32 << zoom) / N as f64;
    let (north, east) = (0.6 * turn * (lat * DEG).cos(), 0.6 * turn);
    [[0.0, 0.0], [1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]]
        .into_iter()
        .map(move |[a, b]| TileKey::at((lat + a * north) * DEG, (lon + b * east) * DEG, zoom).unwrap())
}

/// Says each region's median distance before and now, and returns the whole's now and the regions
/// that got worse.
fn by_region(what: &str, off: &[(&'static str, f64, f64)]) -> (f64, Vec<&'static str>) {
    let mut regions: BTreeMap<&str, (Vec<f64>, Vec<f64>)> = BTreeMap::new();
    for &(region, before, now) in off {
        for name in [region, "all"] {
            let (b, n) = regions.entry(name).or_default();
            b.push(before.abs());
            n.push(now.abs());
        }
    }
    let (mut whole, mut worse) = (f64::NAN, Vec::new());
    for (region, (before, now)) in regions {
        let (count, before, now) = (now.len(), median(before), median(now));
        println!("{what}, {region} ({count}): {now:.2} m, {before:.2} before");
        if region == "all" {
            whole = now;
        } else if now > before {
            worse.push(off.iter().find(|o| o.0 == region).unwrap().0);
        }
    }
    (whole, worse)
}

#[test]
#[ignore = "fetches some 4,000 tiles the first time"]
fn gate_5_surveyed_runways_lie_on_the_ground() {
    let runways = Surveyed::all();
    assert_eq!(runways.len(), 485);
    let keys = runways.iter().flat_map(Surveyed::along).flat_map(|at| under(at, 12).chain(under(at, 14)));
    let grounds = Grounds::new(keys, "2711d5431fc70d737e530266d628bdc767498fddc26dbff767cf4919b0ad8c0f");
    // The note's figures are of zoom 12. The wheels touch zoom 14.
    for zoom in [12, 14] {
        let off: Vec<_> = runways
            .iter()
            .map(|r| (r.region, r.off(&grounds.before, zoom), r.off(&grounds.now, zoom)))
            .collect();
        let (whole, worse) = by_region(&format!("zoom {zoom}"), &off);
        let mut farther: Vec<_> =
            runways.iter().zip(&off).filter(|(_, o)| o.2.abs() > o.1.abs() + 5.0).collect();
        farther.sort_by(|a, b| b.1.2.abs().total_cmp(&a.1.2.abs()));
        println!("{} runways are over 5 m farther off than before", farther.len());
        for (runway, (_, before, now)) in farther.iter().take(12) {
            println!("  {} {}: {now:.1} m, {before:.1} before", runway.region, runway.name);
        }
        assert!(whole <= 2.5, "zoom {zoom}: {whole}");
        assert!(worse.is_empty(), "zoom {zoom}: {worse:?}");
    }
}

#[test]
#[ignore = "fetches some 1,000 tiles the first time"]
fn gate_6_the_ground_is_as_high_at_zoom_14_as_at_zoom_9() {
    let places: Vec<(&str, [f64; 2])> =
        rows("place").iter().map(|r| (r[0], [r[1].parse().unwrap(), r[2].parse().unwrap()])).collect();
    assert_eq!(places.len(), 200);
    let keys = places.iter().flat_map(|(_, at)| under(*at, 9).chain(under(*at, 14)));
    let grounds = Grounds::new(keys, "2b3e6835f185475bad0f197ecaf8ff8759510d637d2ec9653e078e8b28abb1ad");
    let steps: Vec<_> = places
        .iter()
        .map(|&(region, [lat, lon])| {
            let step = |ground: &SurfaceSnapshot| {
                let at = |zoom| ground.resolved_msl(lat * DEG, lon * DEG, zoom).expect("its tile");
                at(14) - at(9)
            };
            (region, step(&grounds.before), step(&grounds.now))
        })
        .collect();
    let (whole, worse) = by_region("zoom 14 from zoom 9", &steps);
    assert!(whole <= 6.0 && worse.is_empty(), "{whole} {worse:?}");
}

/// Not a gate: how many of the database's runways in the far north stand over 10 m off the ground
/// they're laid on, now and while the runways the bit names were raised with it.
#[test]
#[ignore = "fetches some 1,500 tiles the first time"]
fn runways_off_their_ground() {
    let geoid = Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).unwrap();
    let mut runways = Vec::new();
    for entry in vfs_world::catalogue::catalogue().entries() {
        let Some(airport) = entry.airport().filter(|a| a.runways[0].dress.is_some()) else { continue };
        for (row, ends) in entry.row().runways.iter().zip(airport.runways.as_chunks::<2>().0) {
            let a = &ends[0];
            let high = geoid.sample(a.lat, a.lon);
            let north = |south: f64| a.lat > south * DEG;
            let bering = a.lon > 150.0 * DEG || a.lon < -130.0 * DEG;
            if high.abs() > 8.0 && (north(59.0) || north(50.0) && bering) {
                let runway = Surveyed {
                    region: if row.raised { "raised" } else { "not raised" },
                    name: "",
                    ends: [[a.lat / DEG, a.lon / DEG], [a.end_lat / DEG, a.end_lon / DEG]],
                    stated: [a.elevation, a.end_elevation],
                };
                runways.push((
                    format!("{} {}", airport.icao, a.id),
                    if row.raised { high } else { 0.0 },
                    runway,
                ));
            }
        }
    }
    let grounds = Grounds::new(runways.iter().flat_map(|r| r.2.along()).flat_map(|at| under(at, 14)), "");
    for kind in ["raised", "not raised"] {
        let of = runways.iter().filter(|r| r.2.region == kind);
        let mut off: Vec<_> = of
            .map(|(name, raise, r)| (name, r.off(&grounds.before, 14) - raise, r.off(&grounds.now, 14)))
            .collect();
        let far =
            |by: fn(&(&String, f64, f64)) -> f64, m: f64| off.iter().filter(|o| by(o).abs() > m).count();
        println!(
            "{} {kind}: over 10 m off, {} now and {} before; over 5 m, {} and {}",
            off.len(),
            far(|o| o.2, 10.0),
            far(|o| o.1, 10.0),
            far(|o| o.2, 5.0),
            far(|o| o.1, 5.0)
        );
        off.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
        off.iter()
            .take(25)
            .for_each(|(name, before, now)| println!("  {name}: {now:.1} m, {before:.1} before"));
    }
}
