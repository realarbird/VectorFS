//! What the ground at or below sea level is under an airport's map, by hand
//! (docs/design/m8-ground-below-sea-level.md): how much of what the surface calls water the map
//! draws as water, and how much it draws as land. It changes nothing and checks nothing.
//!
//! 1. `VFS_LOW_LIST=<file>` for `list_the_airports`;
//! 2. docs/design/m8-runs/low-ground/fetch.py `<file>` `<folder>`;
//! 3. `VFS_LOW_LIST`, `VFS_LOW_TILES=<folder>` for `ground_below_sea_level_by_the_map`, and with
//!    `VFS_LOW_COVER=<cache folder>` also what ESA WorldCover says of the ground the map draws as land
//!    and the surface calls water. That one fetches its blocks.

use std::{collections::BTreeMap, sync::Arc};
use vfs_core::types::{TerrainSampler, TerrainSurface};
use vfs_world::{
    airports::{Airport, airports, find_airport},
    catalogue::catalogue,
    geoid::Geoid,
    landcover::{CLASS_SIZE, LandCoverTile, WorldCover, build_tile, class},
    pavement::{area, generate},
    surface::SurfaceSnapshot,
    tiles::{TerrainTile, TileKey, inverse_mercator_v},
    vector::{Geometry, Point, VectorFeature, VectorTile, decode_tile},
};

/// Points across a tile, each way: 38 m apart at the equator, 23 m at Amsterdam.
const ACROSS: usize = 64;
/// How many airports by the sea are looked at besides the low ones.
const COASTAL: usize = 40;

/// The lowest of an airport's runway ends, metres over mean sea level.
fn lowest(a: &Airport) -> f64 {
    a.runways.iter().flat_map(|r| [r.elevation, r.end_elevation]).fold(f64::INFINITY, f64::min)
}

/// FNV-1a, to pick airports by nothing about them but their code. It doesn't: codes that start alike
/// come out near each other, so the first pick is eleven airports in Japan, seven in Brazil and so on.
fn pick(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
/// `pick` mixed through (SplitMix64's finalizer), so that codes that start alike land apart.
fn mixed(s: &str) -> u64 {
    let mut h = pick(s);
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}

/// The low airports, every one of the database's with a runway end at or below sea level; the
/// coastal, 40 by their code's hash of those whose lowest end is over 0 and up to 5 m; the second, 40
/// others of those by the hash that mixes; and the typed-in ones among those heights.
#[test]
#[ignore = "by hand: writes VFS_LOW_LIST"]
fn list_the_airports() {
    let six: Vec<String> = airports().into_iter().map(|a| a.icao).collect();
    let all: Vec<Airport> = catalogue().entries().filter_map(|e| e.airport()).collect();
    let mut low = Vec::new();
    let mut coastal = Vec::new();
    for a in all.iter().filter(|a| !six.contains(&a.icao) && area(a).is_ok()) {
        match lowest(a) {
            h if h <= 0.0 => low.push(a),
            h if h <= 5.0 => coastal.push(a),
            _ => {}
        }
    }
    println!("{} low, {} with their lowest end over 0 and up to 5 m", low.len(), coastal.len());
    coastal.sort_by_key(|a| (pick(&a.icao), a.icao.clone()));
    let mut second = coastal.split_off(COASTAL);
    second.sort_by_key(|a| (mixed(&a.icao), a.icao.clone()));
    second.truncate(COASTAL);
    let mut text = String::new();
    let typed: Vec<Airport> = airports().into_iter().filter(|a| lowest(a) <= 5.0).collect();
    for (kind, set) in
        [("low", low), ("coastal", coastal), ("second", second), ("typed", typed.iter().collect())]
    {
        for a in set {
            let keys = area(a).unwrap();
            let x = || keys.iter().map(|k| k.x);
            let y = || keys.iter().map(|k| k.y);
            let of = [x().min(), y().min(), x().max(), y().max()].map(|v| v.unwrap().to_string()).join(" ");
            text += &format!("{kind}\t{}\t{:.1}\t{of}\n", a.icao, lowest(a));
        }
    }
    std::fs::write(std::env::var("VFS_LOW_LIST").expect("set VFS_LOW_LIST"), text).unwrap();
}

/// Whether `p`, in the tile's own units over 0 to 1, lies in one of the feature's polygons.
fn holds<A>(f: &VectorFeature<A>, p: [f64; 2]) -> bool {
    let Geometry::Polygons(polygons) = &f.geometry else { return false };
    let (x, y) = (p[0] * f64::from(f.extent), p[1] * f64::from(f.extent));
    let odd = |ring: &Vec<Point>| {
        let mut inside = false;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (ax, ay, bx, by) = (f64::from(a.x), f64::from(a.y), f64::from(b.x), f64::from(b.y));
            inside ^= (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax;
        }
        inside
    };
    polygons.iter().any(|q| odd(&q.exterior) != q.holes.iter().fold(false, |h, r| h ^ odd(r)))
}

/// What the map draws at a point.
#[derive(Clone, Copy, PartialEq)]
enum Map {
    Water,
    /// Water only part of the year, which the scenery doesn't draw.
    Seasonal,
    Land,
}

fn map_at(tile: &VectorTile, p: [f64; 2]) -> Map {
    let mut seasonal = false;
    for f in &tile.water {
        if f.attributes.brunnel.as_deref() != Some("tunnel") && holds(f, p) {
            if f.attributes.intermittent != Some(true) {
                return Map::Water;
            }
            seasonal = true;
        }
    }
    if seasonal { Map::Seasonal } else { Map::Land }
}

#[derive(Default, Clone, Copy)]
struct Sum {
    /// Square kilometres looked at, and of them those the surface calls water, by the map.
    all: f64,
    wet_water: f64,
    wet_seasonal: f64,
    wet_land: f64,
    /// Of the last, inside the airport's own mapped ground; and how far from the map's water.
    in_field: f64,
    within_50: f64,
    within_200: f64,
    /// Ground the surface calls grass on the map's water: over 0 m, and under 0 m in a strip.
    dry_water: f64,
}

fn row(name: &str, s: &Sum) -> String {
    let wet = s.wet_water + s.wet_seasonal + s.wet_land;
    let share = |v: f64| if wet > 0.0 { 100.0 * v / wet } else { 0.0 };
    format!(
        "{name}\tkm2 {:.1}\tcalled water {wet:.2}: map water {:.1}%, seasonal {:.1}%, land {:.1}%\tland km2 {:.2}: in the field {:.2}, within 50 m of map water {:.2}, 200 m {:.2}\tgrass on map water km2 {:.2}",
        s.all,
        share(s.wet_water),
        share(s.wet_seasonal),
        share(s.wet_land),
        s.wet_land,
        s.in_field,
        s.within_50,
        s.within_200,
        s.dry_water
    )
}

/// What WorldCover says of the ground the surface calls water, square kilometres by its class: where
/// the map draws water too, and where it draws none, which is what the map's word would turn to grass.
#[derive(Default)]
struct Cover {
    water: BTreeMap<u8, f64>,
    turns: BTreeMap<u8, f64>,
    /// Of `turns`, WorldCover's water over 50 m from any the map draws.
    missed: f64,
}

impl Cover {
    fn add(&mut self, other: &Self) {
        for (mine, theirs) in [(&mut self.water, &other.water), (&mut self.turns, &other.turns)] {
            for (k, v) in theirs {
                *mine.entry(*k).or_default() += v;
            }
        }
        self.missed += other.missed;
    }
    fn row(&self, name: &str) -> String {
        let say = |of: &BTreeMap<u8, f64>| {
            let all: f64 = of.values().sum();
            let share = |f: &dyn Fn(u8) -> bool| {
                100.0 * of.iter().filter(|(k, _)| f(**k)).map(|(_, v)| v).sum::<f64>() / all.max(1e-9)
            };
            format!(
                "{all:.2} km2: water {:.1}%, wetland {:.1}%, no data {:.1}%",
                share(&|k| k == class::WATER),
                share(&|k| k == class::WETLAND || k == class::MANGROVE),
                share(&|k| k == class::NO_DATA)
            )
        };
        format!(
            "{name}\tmap water {}\twould turn to grass {}\tits water over 50 m from the map's: {:.3} km2",
            say(&self.water),
            say(&self.turns),
            self.missed
        )
    }
}

#[test]
#[ignore = "by hand: reads VFS_LOW_LIST and VFS_LOW_TILES"]
fn ground_below_sea_level_by_the_map() {
    let folder = std::env::var("VFS_LOW_TILES").expect("set VFS_LOW_TILES");
    let list = std::fs::read_to_string(std::env::var("VFS_LOW_LIST").expect("set VFS_LOW_LIST")).unwrap();
    let geoid = Arc::new(
        Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).expect("geoid"),
    );
    let cover = std::env::var("VFS_LOW_COVER").ok().map(|root| WorldCover::new(Some(root.into())));
    let mut covered: BTreeMap<&str, Cover> = BTreeMap::new();
    let mut sums: BTreeMap<&str, (usize, Sum)> = BTreeMap::new();
    for line in list.lines() {
        let [kind, icao, low, _] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let airport = find_airport(icao).unwrap();
        let keys = area(&airport).unwrap();
        let read = |k: &TileKey, end: &str| std::fs::read(format!("{folder}/{}-{}.{end}", k.x, k.y));
        let mut surface = SurfaceSnapshot::new(Arc::clone(&geoid));
        let mut missing = 0;
        for k in &keys {
            match read(k, "png").ok().and_then(|b| TerrainTile::from_png_mended(*k, &b).ok()) {
                Some(tile) => surface.insert_tile(Arc::new(tile)).unwrap(),
                None => missing += 1,
            }
        }
        let tiles: BTreeMap<TileKey, VectorTile> = keys
            .iter()
            .filter_map(|k| Some((*k, decode_tile(*k, "20261220", &read(k, "pbf").ok()?).ok()?)))
            .collect();
        if missing > 0 || tiles.len() < keys.len() {
            println!(
                "{kind}\t{icao}\t{low}\tNOT READ: {missing} elevation and {} map tiles missing",
                keys.len() - tiles.len()
            );
            continue;
        }
        let paved = match generate(&airport, &tiles.values().collect::<Vec<_>>()) {
            Ok(layout) => {
                surface.set_airport_generated(&airport, &layout).unwrap();
                "taxiways"
            }
            Err(_) => {
                surface.set_airport(&airport).unwrap();
                "runways only"
            }
        };
        let (x0, y0) = (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.y).min().unwrap());
        let (nx, ny) = (
            (keys.iter().map(|k| k.x).max().unwrap() - x0 + 1) as usize * ACROSS,
            (keys.iter().map(|k| k.y).max().unwrap() - y0 + 1) as usize * ACROSS,
        );
        let mut map = vec![Map::Land; nx * ny];
        let mut called = vec![TerrainSurface::Grass; nx * ny];
        let mut field = vec![false; nx * ny];
        let mut metres = 0.0;
        for (j, i) in (0..ny).flat_map(|j| (0..nx).map(move |i| (j, i))) {
            let key = TileKey { z: 14, x: x0 + (i / ACROSS) as u32, y: y0 + (j / ACROSS) as u32 };
            let p = [i, j].map(|v| ((v % ACROSS) as f64 + 0.5) / ACROSS as f64);
            let lat = inverse_mercator_v((f64::from(key.y) + p[1]) / 16384.0);
            let lon = (f64::from(key.x) + p[0]) / 16384.0 * std::f64::consts::TAU - std::f64::consts::PI;
            metres = 40_075_016.686 * lat.cos() / 16384.0 / ACROSS as f64;
            let tile = &tiles[&key];
            let at = j * nx + i;
            map[at] = map_at(tile, p);
            called[at] = surface.sample(lat, lon).surface;
            field[at] = tile
                .aeroways
                .iter()
                .any(|a| a.attributes.class.as_deref() == Some("aerodrome") && holds(a, p));
        }
        let near = |at: usize, reach: f64| {
            let r = (reach / metres).ceil() as i64;
            let (i, j) = ((at % nx) as i64, (at / nx) as i64);
            (-r..=r).flat_map(|dj| (-r..=r).map(move |di| (di, dj))).any(|(di, dj)| {
                let (a, b) = (i + di, j + dj);
                (di as f64).hypot(dj as f64) * metres <= reach
                    && (0..nx as i64).contains(&a)
                    && (0..ny as i64).contains(&b)
                    && map[b as usize * nx + a as usize] == Map::Water
            })
        };
        let km2 = metres * metres / 1e6;
        let mut s = Sum::default();
        for at in 0..nx * ny {
            s.all += km2;
            match (called[at], map[at]) {
                (TerrainSurface::Water, Map::Water) => s.wet_water += km2,
                (TerrainSurface::Water, Map::Seasonal) => s.wet_seasonal += km2,
                (TerrainSurface::Water, Map::Land) => {
                    s.wet_land += km2;
                    s.in_field += if field[at] { km2 } else { 0.0 };
                    s.within_50 += if near(at, 50.0) { km2 } else { 0.0 };
                    s.within_200 += if near(at, 200.0) { km2 } else { 0.0 };
                }
                (TerrainSurface::Grass, Map::Water) => s.dry_water += km2,
                _ => {}
            }
        }
        println!("{}", row(&format!("{kind}\t{icao}\t{low}\t{paved}"), &s));
        if let Some(source) = &cover {
            let mut classes: BTreeMap<TileKey, LandCoverTile> = BTreeMap::new();
            let mut c = Cover::default();
            for at in (0..nx * ny).filter(|&at| called[at] == TerrainSurface::Water) {
                // Its place across the z13 tile that holds it, which is two of the map's across.
                let (i, j) = (at % nx, at / nx);
                let (x, y) = (x0 as usize * ACROSS + i, y0 as usize * ACROSS + j);
                let key = TileKey { z: 13, x: (x / ACROSS / 2) as u32, y: (y / ACROSS / 2) as u32 };
                let tile = classes.entry(key).or_insert_with(|| build_tile(key, source).expect("land cover"));
                let pixel = |v: usize| ((v % (2 * ACROSS)) * 2 + 1) * CLASS_SIZE / (4 * ACROSS);
                let seen = tile.at(pixel(x), pixel(y));
                let of = if map[at] == Map::Water { &mut c.water } else { &mut c.turns };
                *of.entry(seen).or_default() += km2;
                if map[at] != Map::Water && seen == class::WATER && !near(at, 50.0) {
                    c.missed += km2;
                }
            }
            println!("{}", c.row(&format!("cover {kind}\t{icao}")));
            covered.entry(kind).or_default().add(&c);
        }
        let (n, t) = sums.entry(kind).or_default();
        *n += 1;
        t.all += s.all;
        t.wet_water += s.wet_water;
        t.wet_seasonal += s.wet_seasonal;
        t.wet_land += s.wet_land;
        t.in_field += s.in_field;
        t.within_50 += s.within_50;
        t.within_200 += s.within_200;
        t.dry_water += s.dry_water;
    }
    for (kind, c) in &covered {
        println!("{}", c.row(&format!("ALL cover {kind}\t")));
    }
    for (kind, (n, s)) in &sums {
        println!("{}", row(&format!("ALL {kind}\t{n} airports\t\t"), s));
    }
}
