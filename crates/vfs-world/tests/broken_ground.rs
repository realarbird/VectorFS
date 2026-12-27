//! Heights no ground has that the elevation stream's mend leaves in, by hand
//! (docs/design/m8-broken-elevation.md). It changes nothing and checks nothing.
//!
//! `VFS_PITS_LIST=<file>` for `list_the_tiles_by_runways`. `VFS_PITS_TILES=<folder>` holds zoom-14
//! Terrarium tiles as `<x>-<y>.png` for `what_the_mend_leaves`, or of the zoom in `VFS_PITS_ZOOM`.
//! With `VFS_PITS_PIXELS` set it also names every pixel apart at 60 m or 60 m down a trench.

use std::{collections::BTreeSet, sync::Arc};
use vfs_core::{
    geodesy::from_ecef,
    systems::SystemsInitialCondition,
    types::{EnvironmentSnapshot, TerrainSampler, Weather},
};
use vfs_sim::{
    aircraft::{trainer_m7_ground_wind, trainer_with_systems},
    engine::SimulationEngine,
    trim::{InitialCondition, create_state},
};
use vfs_world::{
    airports::{Runway, airports, find_airport},
    catalogue::catalogue,
    geoid::Geoid,
    stream::ElevationStream,
    surface::SurfaceSnapshot,
    tiles::{TILE_SIZE, TerrainTile, TileKey, inverse_mercator_v},
};

/// How far from a runway's middle line its tiles are listed, metres.
const REACH: f64 = 1000.0;

/// A row for each airport of the database, and of the six typed in: its code and the zoom-14 tiles with
/// any ground within `REACH` of one of its runways' middle lines.
#[test]
#[ignore = "by hand: writes VFS_PITS_LIST"]
fn list_the_tiles_by_runways() {
    let six = airports();
    let known: BTreeSet<String> = six.iter().map(|a| a.icao.clone()).collect();
    let others = catalogue().entries().filter_map(|e| e.airport()).filter(|a| !known.contains(&a.icao));
    let mut out = String::new();
    let mut all = BTreeSet::new();
    let mut count = 0;
    for airport in six.iter().cloned().chain(others) {
        let mut tiles = BTreeSet::new();
        for r in &airport.runways {
            let at = |lat: f64, lon: f64| {
                let u = (lon + std::f64::consts::PI) / std::f64::consts::TAU;
                let v = 0.5 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::TAU;
                [u * 16384.0, v * 16384.0]
            };
            let (a, b) = (at(r.lat, r.lon), at(r.end_lat, r.end_lon));
            let reach = REACH / (40_075_016.686 * r.lat.cos() / 16384.0);
            // Along the middle line in steps of a twentieth of the reach, every tile the circle touches.
            let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / (reach / 20.0)).ceil().max(1.0) as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let ends = |v: f64| ((v - reach).floor() as i64, (v + reach).floor() as i64);
                for x in ends(p[0]).0..=ends(p[0]).1 {
                    for y in ends(p[1]).0..=ends(p[1]).1 {
                        let near =
                            [p[0].clamp(x as f64, x as f64 + 1.0), p[1].clamp(y as f64, y as f64 + 1.0)];
                        if (near[0] - p[0]).hypot(near[1] - p[1]) <= reach && (0..16384).contains(&y) {
                            tiles.insert((x.rem_euclid(16384), y));
                        }
                    }
                }
            }
        }
        out += &airport.icao;
        for (x, y) in &tiles {
            out += &format!("\t{x}-{y}");
        }
        out += "\n";
        all.extend(tiles);
        count += 1;
    }
    std::fs::write(std::env::var("VFS_PITS_LIST").expect("set VFS_PITS_LIST"), out).unwrap();
    println!("{count} airports, {} tiles", all.len());
}

/// Steps between neighbouring pixels, metres, over which they're taken for not joined.
const STEPS: [f32; 5] = [30.0, 60.0, 100.0, 200.0, 300.0];

/// The tile's pixels in pieces, where those touching by a side or a corner are joined if their heights are
/// within `step`.
fn pieces(heights: &[f32], step: f32) -> Vec<Vec<usize>> {
    const N: usize = TILE_SIZE;
    let mut seen = vec![false; N * N];
    let mut pieces = Vec::new();
    for first in 0..N * N {
        if std::mem::replace(&mut seen[first], true) {
            continue;
        }
        let (mut piece, mut next) = (vec![first], 0);
        while let Some(&i) = piece.get(next) {
            next += 1;
            let (x, y) = (i % N, i / N);
            for b in y.saturating_sub(1)..=(y + 1).min(N - 1) {
                for a in x.saturating_sub(1)..=(x + 1).min(N - 1) {
                    let j = b * N + a;
                    if !seen[j] && (heights[i] - heights[j]).abs() <= step {
                        seen[j] = true;
                        piece.push(j);
                    }
                }
            }
        }
        pieces.push(piece);
    }
    pieces
}
/// For each pixel whether it's outside the tile's largest piece.
fn apart(heights: &[f32], step: f32) -> Vec<bool> {
    let pieces = pieces(heights, step);
    // The last of the largest, as `max_by_key` takes it.
    let largest = (0..pieces.len()).max_by_key(|&p| pieces[p].len()).unwrap();
    let mut out = vec![true; heights.len()];
    pieces[largest].iter().for_each(|&i| out[i] = false);
    out
}

/// How deep in a trench each pixel lies, metres: how far it's under the lower of the two pixels either
/// side of it, along the row, the column or a diagonal, whichever is most. Nothing on the tile's rim.
fn trench(heights: &[f32]) -> Vec<f32> {
    const N: usize = TILE_SIZE;
    let mut deep = vec![0.0_f32; N * N];
    for y in 1..N - 1 {
        for x in 1..N - 1 {
            let i = y * N + x;
            for d in [1, N, N + 1, N - 1] {
                deep[i] = deep[i].max(heights[i - d].min(heights[i + d]) - heights[i]);
            }
        }
    }
    deep
}
/// Depths of a trench, metres, that are counted.
const DEPTHS: [f32; 5] = [20.0, 30.0, 45.0, 60.0, 100.0];

/// A row for each tile where any pixel is apart or down a trench: its key, how many pixels the mend
/// changed, the lowest and highest as served and as mended, how many are apart at each of `STEPS`, and
/// how many are down a trench of each of `DEPTHS`.
#[test]
#[ignore = "by hand: reads VFS_PITS_TILES"]
fn what_the_mend_leaves() {
    let folder = std::env::var("VFS_PITS_TILES").expect("set VFS_PITS_TILES");
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    files.sort();
    let zoom = std::env::var("VFS_PITS_ZOOM").map_or(14, |z| z.parse().unwrap());
    let pixels = std::env::var_os("VFS_PITS_PIXELS").is_some();
    let (mut read, mut touched) = (0, 0);
    for path in files {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let (x, y) = name.split_once('-').unwrap();
        let key = TileKey::new(zoom, x.parse().unwrap(), y.parse().unwrap()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (Ok(raw), Ok(tile)) =
            (TerrainTile::from_png(key, &bytes), TerrainTile::from_png_mended(key, &bytes))
        else {
            println!("tile\t{name}\tNOT READ");
            continue;
        };
        read += 1;
        let mended = raw.heights().iter().zip(tile.heights()).filter(|(a, b)| a != b).count();
        touched += usize::from(mended > 0);
        let out = STEPS.map(|s| apart(tile.heights(), s).into_iter().filter(|&a| a).count());
        let deep = trench(tile.heights());
        let down = DEPTHS.map(|d| deep.iter().filter(|&&v| v > d).count());
        if pixels {
            for (i, out) in apart(tile.heights(), 60.0).into_iter().enumerate() {
                if out || deep[i] > 60.0 {
                    let (x, y) = (i % TILE_SIZE, i / TILE_SIZE);
                    println!("pixel\t{name}\t{x}\t{y}\t{:.0}\t{:.0}", raw.heights()[i], tile.heights()[i]);
                }
            }
        }
        if mended > 0 || out[0] > 0 || down[0] > 0 {
            let ends = |h: &[f32]| {
                format!(
                    "{:.0} {:.0}",
                    h.iter().copied().fold(f32::INFINITY, f32::min),
                    h.iter().copied().fold(f32::NEG_INFINITY, f32::max)
                )
            };
            println!(
                "tile\t{name}\tmended {mended}\tserved {}\tnow {}\tapart {out:?}\ttrench {down:?}",
                ends(raw.heights()),
                ends(tile.heights())
            );
        }
    }
    println!("ALL\t{read} tiles read, {touched} changed by the mend");
}

/// For gates E1 to E5 of docs/design/m8-broken-elevation.md, over the tiles in `VFS_PITS_TILES`: each tile's
/// hash as mended, every pixel the mend changed, and how many are left that the note's steps 1 and 2 call a
/// trench or a pit, counted here and not by the mend.
#[test]
#[ignore = "by hand: reads VFS_PITS_TILES"]
fn what_it_mends() {
    let folder = std::env::var("VFS_PITS_TILES").expect("set VFS_PITS_TILES");
    let zoom = std::env::var("VFS_PITS_ZOOM").map_or(14, |z| z.parse().unwrap());
    let mut names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(|f| Some(f.unwrap().file_name().to_str()?.strip_suffix(".png")?.to_owned()))
        .collect();
    names.sort();
    for name in names {
        let (x, y) = name.split_once('-').unwrap();
        let key = TileKey::new(zoom, x.parse().unwrap(), y.parse().unwrap()).unwrap();
        let bytes = std::fs::read(format!("{folder}/{name}.png")).unwrap();
        let Ok(tile) = TerrainTile::from_png_mended(key, &bytes) else {
            println!("hash\t{name}\tnone");
            continue;
        };
        println!("hash\t{name}\t{}", tile.content_hash());
        let raw = TerrainTile::from_png(key, &bytes).unwrap();
        for (i, (a, b)) in raw.heights().iter().zip(tile.heights()).enumerate().filter(|(_, (a, b))| a != b) {
            println!("mend\t{name}\t{}\t{}\t{a}\t{b}", i % TILE_SIZE, i / TILE_SIZE);
        }
        let h = tile.heights();
        let trenches = trench(h).iter().zip(h).filter(|&(&d, &h)| h < -50.0 && d > 45.0).count();
        let pits: usize = pieces(h, 100.0)
            .into_iter()
            .filter(|p| p.len() < 512 && p.iter().all(|&i| h[i] < -50.0))
            .map(|p| p.len())
            .sum();
        if trenches + pits > 0 {
            println!("left\t{name}\t{trenches} down a trench\t{pits} in pits");
        }
    }
}

/// For gate E9: how long the mend takes on the tiles in `VFS_PITS_TILES` that have nothing wrong, those with
/// ground under -50 m apart. The mend is what reading a tile mended takes over reading it as served, the best
/// of nine goes each.
#[test]
#[ignore = "by hand: reads VFS_PITS_TILES, in a release build"]
fn how_long_the_mend_takes() {
    let folder = std::env::var("VFS_PITS_TILES").expect("set VFS_PITS_TILES");
    let best = |go: &dyn Fn() -> TerrainTile| {
        (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(go());
                t.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::INFINITY, f64::min)
    };
    // Tiles, milliseconds in all, and the slowest.
    let mut by_kind = [(0, 0.0, 0.0_f64); 2];
    for file in std::fs::read_dir(&folder).unwrap() {
        let path = file.unwrap().path();
        let Some(name) = path.file_name().unwrap().to_str().unwrap().strip_suffix(".png") else { continue };
        let (x, y) = name.split_once('-').unwrap();
        let key = TileKey::new(14, x.parse().unwrap(), y.parse().unwrap()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let raw = TerrainTile::from_png(key, &bytes).unwrap();
        let Ok(mended) = TerrainTile::from_png_mended(key, &bytes) else { continue };
        if raw.content_hash() != mended.content_hash() {
            continue;
        }
        let ms = best(&|| TerrainTile::from_png_mended(key, &bytes).unwrap())
            - best(&|| TerrainTile::from_png(key, &bytes).unwrap());
        let kind = &mut by_kind[usize::from(raw.heights().iter().any(|&h| h < -50.0))];
        *kind = (kind.0 + 1, kind.1 + ms, kind.2.max(ms));
    }
    for (name, (n, all, most)) in ["none under -50 m", "some under -50 m"].iter().zip(by_kind) {
        println!("time\t{name}\t{n} tiles\t{:.3} ms each\t{most:.3} ms at most", all / f64::from(n));
    }
}

/// Where a tile's pixel lies, radians.
fn place(key: TileKey, x: usize, y: usize) -> [f64; 2] {
    let n = f64::from(1_u32 << key.z);
    let at = |t: u32, p: usize| (f64::from(t) + (p as f64 + 0.5) / TILE_SIZE as f64) / n;
    [inverse_mercator_v(at(key.y, y)), at(key.x, x) * std::f64::consts::TAU - std::f64::consts::PI]
}
/// How far `at` is from a runway's middle line, metres, near enough over a few kilometres.
fn from_runway(r: &Runway, at: [f64; 2]) -> f64 {
    let flat = |lat: f64, lon: f64| [(lon - r.lon) * r.lat.cos() * 6_371_000.0, (lat - r.lat) * 6_371_000.0];
    let (b, p) = (flat(r.end_lat, r.end_lon), flat(at[0], at[1]));
    let t = ((p[0] * b[0] + p[1] * b[1]) / (b[0] * b[0] + b[1] * b[1])).clamp(0.0, 1.0);
    (p[0] - t * b[0]).hypot(p[1] - t * b[1])
}
fn read(folder: &str, key: TileKey) -> Option<TerrainTile> {
    let bytes = std::fs::read(format!("{folder}/{}-{}.png", key.x, key.y)).ok()?;
    TerrainTile::from_png_mended(key, &bytes).ok()
}

fn geoid() -> Arc<Geoid> {
    Arc::new(Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).expect("geoid"))
}

/// The surface once the app's own elevation stream has all it can have of `keys` from `cache`, or the network.
fn streamed(cache: &str, keys: &[TileKey]) -> SurfaceSnapshot {
    let mut stream = ElevationStream::new(SurfaceSnapshot::new(geoid()), Some(cache.into()), None);
    let began = std::time::Instant::now();
    // It doesn't count those that failed, for the time it lets them be.
    while stream.want(keys.iter().map(|&key| (key, 1.0))) > 0 {
        assert!(began.elapsed().as_secs() < 120, "{:?}", stream.failing());
        std::thread::sleep(std::time::Duration::from_millis(2));
        stream.pump();
    }
    (*stream.terrain().snapshot()).clone()
}

/// The tiles with no ground in them that each line of `VFS_PITS_LIST` names (`<icao or name>\tx-y…`), loaded with
/// those round them from the cache `VFS_PITS_CACHE`: how far each is from the tile over it, how much of that one's
/// quarter had no ground of its own either, and the steps where it meets a tile that has.
#[test]
#[ignore = "by hand: reads VFS_PITS_LIST and VFS_PITS_CACHE"]
fn black_tiles() {
    let cache = std::env::var("VFS_PITS_CACHE").expect("set VFS_PITS_CACHE");
    let list = std::fs::read_to_string(std::env::var("VFS_PITS_LIST").expect("set VFS_PITS_LIST")).unwrap();
    let bytes = |key: TileKey| {
        std::fs::read(format!("{cache}/terrarium/{}/{}/{}", key.z, key.x, key.y)).expect("it's in the cache")
    };
    for line in list.lines() {
        let mut parts = line.split('\t');
        let name = parts.next().unwrap();
        let airport = find_airport(name);
        let black: Vec<TileKey> = parts
            .map(|t| {
                let (x, y) = t.split_once('-').unwrap();
                TileKey::new(14, x.parse().unwrap(), y.parse().unwrap()).unwrap()
            })
            .collect();
        let mut keys: Vec<TileKey> =
            black.iter().flat_map(|&k| std::iter::once(k).chain(k.neighbours())).collect();
        keys.sort();
        keys.dedup();
        let surface = streamed(&cache, &keys);
        let none = |key: TileKey| TerrainTile::from_png_mended(key, &bytes(key)).is_err();
        for key in keys.iter().filter(|&&key| !none(key)) {
            let as_it_was = TerrainTile::from_png_mended(*key, &bytes(*key)).unwrap();
            let same = surface.tiles().get(key).map(|tile| tile.content_hash() == as_it_was.content_hash());
            assert_eq!(same, Some(true), "{} has ground of its own", key.name());
        }
        for &key in &black {
            assert!(none(key), "{} has ground", key.name());
            let Some(tile) = surface.tiles().get(&key) else {
                println!("black\t{name}\t{}\tnot made", key.name());
                continue;
            };
            let over = TileKey { z: 13, x: key.x / 2, y: key.y / 2 };
            let mut alone = SurfaceSnapshot::new(geoid());
            alone.insert_tile(Arc::new(TerrainTile::from_png_mended(over, &bytes(over)).unwrap())).unwrap();
            let mut off = 0.0_f64;
            for (i, &h) in tile.heights().iter().enumerate() {
                let [lat, lon] = place(key, i % TILE_SIZE, i / TILE_SIZE);
                off = off.max((f64::from(h) - alone.sample_height(lat, lon).height_msl).abs());
                assert!(surface.ready(lat, lon));
            }
            let raw = TerrainTile::from_png(over, &bytes(over)).unwrap();
            let half = TILE_SIZE / 2;
            let quarter =
                |i: usize| (key.y as usize % 2 * half + i / half, key.x as usize % 2 * half + i % half);
            let filled = (0..half * half)
                .map(quarter)
                .filter(|&(r, q)| !(-11_500.0..=9_000.0).contains(&raw.heights()[r * TILE_SIZE + q]))
                .count();
            let lowest = tile.heights().iter().copied().fold(f32::INFINITY, f32::min);
            println!("black\t{name}\t{}\t{off:.4} m off\t{filled} filled\tlowest {lowest:.1} m", key.name());
            // Its own rim against the posts beside it, over each side where the tile has ground.
            for (side, dx, dy) in [("east", 1, 0), ("west", -1, 0), ("south", 0, 1), ("north", 0, -1)] {
                let beside =
                    TileKey { z: 14, x: key.x.wrapping_add_signed(dx), y: key.y.wrapping_add_signed(dy) };
                if none(beside) {
                    continue;
                }
                let theirs = &surface.tiles()[&beside];
                let last = TILE_SIZE - 1;
                let mut steps: Vec<(f32, usize, f32)> = (0..TILE_SIZE)
                    .map(|k| {
                        let (own, its, inner) = match side {
                            "east" => ((last, k), (0, k), (last - 1, k)),
                            "west" => ((0, k), (last, k), (1, k)),
                            "south" => ((k, last), (k, 0), (k, last - 1)),
                            _ => ((k, 0), (k, last), (k, 1)),
                        };
                        let at =
                            |tile: &TerrainTile, (x, y): (usize, usize)| tile.heights()[y * TILE_SIZE + x];
                        let own_height = at(tile, own);
                        ((own_height - at(theirs, its)).abs(), k, (own_height - at(tile, inner)).abs())
                    })
                    .collect();
                steps.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (most, k, _) = steps[last];
                let mut slopes: Vec<f32> = steps.iter().map(|s| s.2).collect();
                slopes.sort_by(f32::total_cmp);
                let (x, y) = match side {
                    "east" => (last, k),
                    "west" => (0, k),
                    "south" => (k, last),
                    _ => (k, 0),
                };
                let at = place(key, x, y);
                let away = airport.as_ref().map_or(f64::INFINITY, |a| {
                    a.runways.iter().map(|r| from_runway(r, at)).fold(f64::INFINITY, f64::min)
                });
                println!(
                    "seam\t{name}\t{}\t{side}\tlargest {most:.2} m at {:.6} {:.6}, {away:.0} m from a runway\tmiddle {:.2} m\tits own slope there: middle {:.2}, largest {:.2} m",
                    key.name(),
                    at[0].to_degrees(),
                    at[1].to_degrees(),
                    steps[TILE_SIZE / 2].0,
                    slopes[TILE_SIZE / 2],
                    slopes[last],
                );
            }
        }
    }
}

/// For each airport of `VFS_PITS_LIST` with a tile in `VFS_PITS_TILES`: how many mended pixels within
/// `REACH` of a runway's middle line are apart at 100 m, in pieces of under 512, or 60 m down a trench,
/// the nearest of them, and the lowest.
#[test]
#[ignore = "by hand: reads VFS_PITS_LIST and VFS_PITS_TILES"]
fn how_near_the_runways() {
    let folder = std::env::var("VFS_PITS_TILES").expect("set VFS_PITS_TILES");
    let list = std::fs::read_to_string(std::env::var("VFS_PITS_LIST").expect("set VFS_PITS_LIST")).unwrap();
    for line in list.lines() {
        let mut parts = line.split('\t');
        let icao = parts.next().unwrap();
        let keys = parts.map(|t| {
            let (x, y) = t.split_once('-').unwrap();
            TileKey::new(14, x.parse().unwrap(), y.parse().unwrap()).unwrap()
        });
        let tiles: Vec<TerrainTile> = keys.filter_map(|k| read(&folder, k)).collect();
        if tiles.is_empty() {
            continue;
        }
        let airport = find_airport(icao).unwrap();
        let (mut count, mut near, mut low) = (0, (f64::INFINITY, String::new()), f32::INFINITY);
        for tile in &tiles {
            let out = apart(tile.heights(), 100.0);
            let deep = trench(tile.heights());
            let small = out.iter().filter(|&&a| a).count() < 512;
            for i in (0..out.len()).filter(|&i| (out[i] && small) || deep[i] > 60.0) {
                let at = place(tile.key, i % TILE_SIZE, i / TILE_SIZE);
                let d = airport.runways.iter().map(|r| from_runway(r, at)).fold(f64::INFINITY, f64::min);
                if d <= REACH {
                    count += 1;
                    low = low.min(tile.heights()[i]);
                    if d < near.0 {
                        near = (
                            d,
                            format!(
                                "{:.5} {:.5}, {:.0} m",
                                at[0].to_degrees(),
                                at[1].to_degrees(),
                                tile.heights()[i]
                            ),
                        );
                    }
                }
            }
        }
        if count > 0 {
            println!(
                "near\t{icao}\t{}\t{count} pixels\tnearest {:.0} m at {}\tlowest {low:.0} m",
                airport.name, near.0, near.1
            );
        }
    }
}

/// The app's two airplanes rolled at 20 kt, engine idling and brakes off, toward the pixel at
/// `VFS_PITS_AT` (`<icao> <lat> <lon>`, degrees) from 60 m out on the side of the nearest runway: how low
/// the ground under the CG and under the airplane goes, and how the roll ends.
#[test]
#[ignore = "by hand: reads VFS_PITS_AT and VFS_PITS_TILES, or VFS_PITS_CACHE"]
fn rolled_into_it() {
    let folder = std::env::var("VFS_PITS_TILES").unwrap_or_default();
    let place = std::env::var("VFS_PITS_AT").expect("set VFS_PITS_AT");
    let [icao, lat, lon] = place.split(' ').collect::<Vec<_>>()[..] else { panic!("{place}") };
    let (lat, lon) = (lat.parse::<f64>().unwrap().to_radians(), lon.parse::<f64>().unwrap().to_radians());
    let airport = find_airport(icao).unwrap();
    let centre = TileKey::at(lat, lon, 14).unwrap();
    let keys: Vec<TileKey> = std::iter::once(centre).chain(centre.neighbours()).collect();
    // With `VFS_PITS_CACHE` they come as the app has them, by its stream from that cache.
    let mut surface = match std::env::var("VFS_PITS_CACHE") {
        Ok(cache) => streamed(&cache, &keys),
        Err(_) => {
            let mut surface = SurfaceSnapshot::new(geoid());
            for tile in keys.iter().filter_map(|&key| read(&folder, key)) {
                surface.insert_tile(Arc::new(tile)).unwrap();
            }
            surface
        }
    };
    let held = surface.tiles().len();
    // With `VFS_PITS_LAYOUT` the layout the app generates is loaded too, from the map's tiles there, .pbf.
    if std::env::var_os("VFS_PITS_LAYOUT").is_some() {
        use vfs_world::pavement::{area, generate};
        let tiles: Vec<_> = area(&airport)
            .unwrap()
            .into_iter()
            .map(|k| {
                let bytes = std::fs::read(format!("{folder}/{}-{}.pbf", k.x, k.y)).unwrap();
                vfs_world::vector::decode_tile(k, "by hand", &bytes).unwrap()
            })
            .collect();
        let layout = generate(&airport, &tiles.iter().collect::<Vec<_>>()).expect("a layout");
        surface.set_airport_generated(&airport, &layout).unwrap();
        println!("layout\t{icao}\t{} map tiles", tiles.len());
    } else {
        surface.set_airport(&airport).unwrap();
    }
    let terrain = Arc::new(surface);
    // Out from the pixel toward the nearest point of the nearest runway, and back at it.
    let toward = |r: &Runway| {
        let (e, n) = ((r.end_lon - r.lon) * lat.cos(), r.end_lat - r.lat);
        let t = (((lon - r.lon) * lat.cos() * e + (lat - r.lat) * n) / (e * e + n * n)).clamp(0.0, 1.0);
        [r.lat + t * n - lat, (r.lon + t * (r.end_lon - r.lon) - lon) * lat.cos()]
    };
    let runway = airport
        .runways
        .iter()
        .min_by(|a, b| from_runway(a, [lat, lon]).total_cmp(&from_runway(b, [lat, lon])))
        .unwrap();
    let [north, east] = toward(runway);
    let long = north.hypot(east);
    let out = 60.0 / 6_371_000.0 / long;
    let start = [lat + north * out, lon + east * out / lat.cos()];
    let heading = (-east).atan2(-north).rem_euclid(std::f64::consts::TAU);
    println!("roll\t{place}\t{held} tiles, from {:.0} m off {}", from_runway(runway, [lat, lon]), runway.id);
    for (name, a) in [("Systems", trainer_with_systems()), ("M7", trainer_m7_ground_wind())] {
        let here = terrain.sample(start[0], start[1]);
        let wheels = a.gear.iter().map(|g| g.position[2] + g.radius).fold(0.0, f64::max);
        let begin = InitialCondition {
            lat: start[0],
            lon: start[1],
            altitude_msl: here.height_msl + wheels,
            heading,
            airspeed: 20.0 * 0.514_444,
            ..Default::default()
        };
        let env = EnvironmentSnapshot {
            terrain: terrain.clone(),
            weather: Weather::default(),
            utc: 1_793_545_200_000.0,
            turbulence_seed: 172,
        };
        let mut state = create_state(&a, &env, &begin, 0.0).expect("a start");
        state.rpm = 650.0;
        let mut controls = vfs_core::types::neutral_controls();
        let running = SystemsInitialCondition::Running;
        vfs_sim::systems::initialize(&mut state, &mut controls, &a, &env, running).expect("its systems");
        let mut e = SimulationEngine::from_state(env, state, controls, a.clone()).expect("an engine");
        e.paused = false;
        let first = here.height_ellipsoid;
        let trace = std::env::var_os("VFS_PITS_TRACE").is_some();
        let (mut ground, mut plane, mut most) = (0.0_f64, f64::INFINITY, f64::NEG_INFINITY);
        let (mut end, mut fastest) = ("still going after 40 s".to_owned(), 0.0_f64);
        for tick in 0..40 * 120 {
            let paused = match e.step() {
                Ok(s) => s.paused,
                Err(err) => {
                    end = format!("the step fails after {:.1} s: {err:?}", f64::from(tick) / 120.0);
                    break;
                }
            };
            let g = from_ecef(e.state.position);
            let under = terrain.sample(g.lat, g.lon).height_ellipsoid - first;
            ground = ground.min(under);
            plane = plane.min(g.altitude - first);
            most = most.max(g.altitude - first);
            fastest = fastest.max(vfs_core::math::norm(e.state.velocity) / 0.514_444);
            if trace && tick % 30 == 0 {
                let gone =
                    ((g.lat - start[0]) * 6_371_000.0).hypot((g.lon - start[1]) * lat.cos() * 6_371_000.0);
                println!(
                    "at\t{:.2} s\tgone {gone:.1} m\tground {under:.1}\tairplane {:.2}\tspeed {:.1}",
                    f64::from(tick) / 120.0,
                    g.altitude - first,
                    vfs_core::math::norm(e.state.velocity)
                );
            }
            if paused {
                end = format!("{:?} after {:.1} s", e.pause_reason, f64::from(tick) / 120.0);
                break;
            }
        }
        println!(
            "roll\t{name}\tstarts on {:?} at {:.1} m\tlowest ground under it {ground:.0} m\tit went from {plane:.1} to {most:.1} m\tat most {fastest:.1} kt\t{end}",
            here.surface, here.height_msl
        );
    }
}

/// How high the scenery's rule draws each still water of the tiles `VFS_PITS_KEYS` ("x-y x-y"), read from
/// `VFS_PITS_TILES`: flat at the lowest ground along its shore (mesh.rs), against its shore's median. Only
/// those over 20 m apart.
#[test]
#[ignore = "by hand: reads VFS_PITS_TILES and VFS_PITS_KEYS"]
fn lakes_by_a_hole() {
    use vfs_world::vector::{Geometry, decode_tile};
    let folder = std::env::var("VFS_PITS_TILES").expect("set VFS_PITS_TILES");
    for name in std::env::var("VFS_PITS_KEYS").expect("set VFS_PITS_KEYS").split(' ') {
        let (x, y) = name.split_once('-').unwrap();
        let key = TileKey::new(14, x.parse().unwrap(), y.parse().unwrap()).unwrap();
        let geoid =
            Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).expect("geoid");
        let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
        for near in std::iter::once(key).chain(key.neighbours()) {
            if let Some(tile) = read(&folder, near) {
                surface.insert_tile(Arc::new(tile)).unwrap();
            }
        }
        let map =
            decode_tile(key, "by hand", &std::fs::read(format!("{folder}/{name}.pbf")).unwrap()).unwrap();
        for (index, water) in map.water.iter().enumerate() {
            let class = water.attributes.class.as_deref().unwrap_or("-");
            let Geometry::Polygons(polygons) = &water.geometry else { continue };
            for (part, polygon) in polygons.iter().enumerate().filter(|_| !matches!(class, "ocean" | "river"))
            {
                let mut shore: Vec<f64> = polygon
                    .exterior
                    .iter()
                    .map(|p| {
                        let across = |t: u32, p: i32| {
                            (f64::from(t) + f64::from(p) / f64::from(water.extent)) / 16384.0
                        };
                        let lon = across(key.x, p.x) * std::f64::consts::TAU - std::f64::consts::PI;
                        surface.sample(inverse_mercator_v(across(key.y, p.y)), lon).height_msl
                    })
                    .collect();
                shore.sort_by(f64::total_cmp);
                let (level, middle) = (shore[0], shore[shore.len() / 2]);
                if middle - level > 20.0 {
                    println!(
                        "lake\t{name}\t{class} {index} {part}\t{} corners\tdrawn at {level:.1} m\tits shore's middle {middle:.1} m",
                        shore.len()
                    );
                }
            }
        }
    }
}
