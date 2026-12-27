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

/// Pixels across a tile for the finer look: zoom 14's own, 9.6 m at the equator and 5.8 m at Amsterdam.
const PIXELS: usize = 256;
/// How far from a runway's middle line the finer look goes, metres, as m8-below-sea-level.md's does.
const REACH: f64 = 1000.0;

/// Which of a tile's pixels the scenery draws as water, by their middles.
fn water_pixels(tile: &VectorTile) -> Vec<bool> {
    let mut wet = vec![false; PIXELS * PIXELS];
    for f in &tile.water {
        if f.attributes.brunnel.as_deref() == Some("tunnel") || f.attributes.intermittent == Some(true) {
            continue;
        }
        let Geometry::Polygons(polygons) = &f.geometry else { continue };
        let unit = f64::from(f.extent) / PIXELS as f64;
        for q in polygons {
            for row in 0..PIXELS {
                let y = (row as f64 + 0.5) * unit;
                let mut cuts: Vec<f64> = Vec::new();
                for ring in std::iter::once(&q.exterior).chain(&q.holes) {
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        let (ax, ay, bx, by) =
                            (f64::from(a.x), f64::from(a.y), f64::from(b.x), f64::from(b.y));
                        if (ay > y) != (by > y) {
                            cuts.push((bx - ax) * (y - ay) / (by - ay) + ax);
                        }
                    }
                }
                cuts.sort_by(f64::total_cmp);
                for pair in cuts.as_chunks::<2>().0 {
                    let first = (pair[0] / unit - 0.5).ceil().max(0.0) as usize;
                    let end = ((pair[1] / unit - 0.5).ceil().max(0.0) as usize).min(PIXELS);
                    if first < end {
                        wet[row * PIXELS + first..row * PIXELS + end].fill(true);
                    }
                }
            }
        }
    }
    wet
}

/// How far each pixel is from the nearest that `is`, in pixels, exactly: the lower envelope of
/// parabolas, along the rows and then the columns.
fn distance(is: &[bool], nx: usize) -> Vec<f64> {
    fn along(f: &[f64]) -> Vec<f64> {
        let mut hull: Vec<(usize, f64)> = Vec::new();
        for q in (0..f.len()).filter(|&q| f[q].is_finite()) {
            let mut from = f64::NEG_INFINITY;
            while let Some(&(p, start)) = hull.last() {
                let (a, b) = (p as f64, q as f64);
                from = ((f[q] + b * b) - (f[p] + a * a)) / (2.0 * (b - a));
                if from > start {
                    break;
                }
                hull.pop();
                from = f64::NEG_INFINITY;
            }
            hull.push((q, from));
        }
        let mut k = 0;
        (0..f.len())
            .map(|x| {
                if hull.is_empty() {
                    return f64::INFINITY;
                }
                while k + 1 < hull.len() && hull[k + 1].1 <= x as f64 {
                    k += 1;
                }
                let d = x as f64 - hull[k].0 as f64;
                d * d + f[hull[k].0]
            })
            .collect()
    }
    let ny = is.len() / nx;
    let mut d: Vec<f64> = is.iter().map(|&t| if t { 0.0 } else { f64::INFINITY }).collect();
    for row in d.chunks_exact_mut(nx) {
        row.copy_from_slice(&along(row));
    }
    for i in 0..nx {
        let column = along(&(0..ny).map(|j| d[j * nx + i]).collect::<Vec<_>>());
        (0..ny).for_each(|j| d[j * nx + i] = column[j]);
    }
    d.iter().map(|v| v.sqrt()).collect()
}

/// `distance` against the slow, plain way. `water_pixels` is checked against `map_at` as it runs.
#[test]
fn the_finer_look_measures_what_it_says() {
    let (nx, ny) = (23, 17);
    let is: Vec<bool> = (0..nx * ny).map(|i| mixed(&i.to_string()).is_multiple_of(29)).collect();
    let d = distance(&is, nx);
    for (at, d) in d.into_iter().enumerate() {
        let slow = (0..nx * ny)
            .filter(|&b| is[b])
            .map(|b| {
                let (dx, dy) = ((at % nx) as f64 - (b % nx) as f64, (at / nx) as f64 - (b / nx) as f64);
                dx.hypot(dy)
            })
            .fold(f64::INFINITY, f64::min);
        assert!((d - slow).abs() < 1e-9, "{at}: {d} and {slow}");
    }
}

/// Square kilometres within 1 km of the runways, of the ground the surface calls water today.
#[derive(Default, Clone)]
struct Cells {
    ground: f64,
    /// By the map (land, water) and then WorldCover (water, marsh, no data, anything else).
    both: [[f64; 4]; 2],
    /// The map's water that comes out dry: by the cover's own pixels, and by cells of four of ours.
    lost_fine: f64,
    lost: f64,
    /// The map's water, and what of it the cells lose, by how wide it is there: under 25 m, 50, 100, over.
    width: [[f64; 2]; 4],
    /// What the cells lose, by how far in from the map's shore: up to 25 m, 50, 100, farther.
    shore: [f64; 4],
    /// The map's land that stays water by the cells, and that of it over 50 m from the map's water.
    stays: f64,
    stays_far: f64,
    /// That last by the map's land cover.
    cover: BTreeMap<String, f64>,
    /// Ground where the cells and the cover's own pixels differ: as they'd be, with each tile's rows
    /// upside down, a cell off to the side, and with dry and water swapped.
    differs: [f64; 4],
    /// Points along the map's rivers and canals, then its ditches, drains and streams: called water today,
    /// dry by the cover's pixels, dry by the cells.
    lines: [[usize; 3]; 2],
}

impl Cells {
    fn add(&mut self, o: &Self) {
        let into = |a: &mut [f64], b: &[f64]| a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
        self.ground += o.ground;
        self.lost_fine += o.lost_fine;
        self.lost += o.lost;
        self.stays += o.stays;
        self.stays_far += o.stays_far;
        self.both.iter_mut().zip(&o.both).for_each(|(a, b)| into(a, b));
        self.width.iter_mut().zip(&o.width).for_each(|(a, b)| into(a, b));
        into(&mut self.shore, &o.shore);
        into(&mut self.differs, &o.differs);
        for (k, v) in &o.cover {
            *self.cover.entry(k.clone()).or_default() += v;
        }
        for (a, b) in self.lines.iter_mut().zip(&o.lines) {
            a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
        }
    }
    fn row(&self, name: &str) -> String {
        let list = |v: &[f64]| v.iter().map(|v| format!("{v:.3}")).collect::<Vec<_>>().join(" ");
        format!(
            "{name}\tground {:.2}\tmap land: cover {}\tmap water: cover {}\tlost {:.3} fine {:.3}\tby width {}\tby shore {}\tstays {:.3} far {:.3} {:?}\tdiffers {}\tlines {:?}",
            self.ground,
            list(&self.both[0]),
            list(&self.both[1]),
            self.lost,
            self.lost_fine,
            self.width.iter().map(|w| format!("{:.3}/{:.3}", w[1], w[0])).collect::<Vec<_>>().join(" "),
            list(&self.shore),
            self.stays,
            self.stays_far,
            self.cover.iter().map(|(k, v)| format!("{k} {v:.3}")).collect::<Vec<_>>(),
            list(&self.differs),
            self.lines
        )
    }
}

/// A map of dry ground made from WorldCover in cells of four zoom-14 pixels, dry where at least half
/// is neither its water nor without data (m8-below-sea-level.md), against the water the map draws.
#[test]
#[ignore = "by hand: reads VFS_LOW_LIST, VFS_LOW_TILES, VFS_LOW_COVER and VFS_LOW_LINES"]
fn the_dry_map_against_the_maps_water() {
    let set = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let (folder, source) = (set("VFS_LOW_TILES"), WorldCover::new(Some(set("VFS_LOW_COVER").into())));
    let list = std::fs::read_to_string(set("VFS_LOW_LIST")).unwrap();
    let mut lines: BTreeMap<String, Vec<(String, String, f64, f64)>> = BTreeMap::new();
    for l in std::fs::read_to_string(set("VFS_LOW_LINES")).unwrap().lines() {
        let [icao, class, name, x, y] = l.split('\t').collect::<Vec<_>>()[..] else { panic!("{l}") };
        lines.entry(icao.to_owned()).or_default().push((
            class.to_owned(),
            name.to_owned(),
            x.parse().unwrap(),
            y.parse().unwrap(),
        ));
    }
    let geoid = Arc::new(
        Geoid::parse_pgm(include_bytes!("../../../public/assets/geoid-egm96-15.pgm")).expect("geoid"),
    );
    println!(
        "km2 within 1 km of the runways, called water today. cover: water, marsh, no data, else. by width: lost/all, under 25 m, 50, 100, over. by shore: up to 25 m, 50, 100, farther. differs: as made, upside down, a cell off, swapped. lines: [called water, dry by the pixels, dry by the cells] of rivers and canals, then of ditches, drains and streams"
    );
    let mut sums: BTreeMap<&str, Cells> = BTreeMap::new();
    for line in list.lines() {
        let [kind, icao, ..] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let airport = find_airport(icao).unwrap();
        let keys = area(&airport).unwrap();
        let read = |k: &TileKey, end: &str| std::fs::read(format!("{folder}/{}-{}.{end}", k.x, k.y)).unwrap();
        let mut surface = SurfaceSnapshot::new(Arc::clone(&geoid));
        for k in &keys {
            surface
                .insert_tile(Arc::new(TerrainTile::from_png_mended(*k, &read(k, "png")).unwrap()))
                .unwrap();
        }
        let tiles: BTreeMap<TileKey, VectorTile> =
            keys.iter().map(|k| (*k, decode_tile(*k, "20261220", &read(k, "pbf")).unwrap())).collect();
        match generate(&airport, &tiles.values().collect::<Vec<_>>()) {
            Ok(layout) => surface.set_airport_generated(&airport, &layout).unwrap(),
            Err(_) => surface.set_airport(&airport).unwrap(),
        }
        let (x0, y0) = (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.y).min().unwrap());
        let nx = (keys.iter().map(|k| k.x).max().unwrap() - x0 + 1) as usize * PIXELS;
        let ny = (keys.iter().map(|k| k.y).max().unwrap() - y0 + 1) as usize * PIXELS;
        let mut wet = vec![false; nx * ny];
        for (k, tile) in &tiles {
            let (i, j) = ((k.x - x0) as usize * PIXELS, (k.y - y0) as usize * PIXELS);
            let pixels = water_pixels(tile);
            for at in (0..PIXELS * PIXELS).step_by(97) {
                let p = [at % PIXELS, at / PIXELS].map(|v| (v as f64 + 0.5) / PIXELS as f64);
                assert_eq!(pixels[at], map_at(tile, p) == Map::Water, "{icao} {k:?} {p:?}");
            }
            for (r, row) in pixels.as_chunks::<PIXELS>().0.iter().enumerate() {
                wet[(j + r) * nx + i..][..PIXELS].copy_from_slice(row);
            }
        }
        // WorldCover's pixels are two of ours across, and a cell is two of them.
        let (cx, cy) = (nx / 2, ny / 2);
        let mut classes: BTreeMap<TileKey, LandCoverTile> = BTreeMap::new();
        let class_at: Vec<u8> = (0..cx * cy)
            .map(|at| {
                let (x, y) = (x0 as usize * PIXELS / 2 + at % cx, y0 as usize * PIXELS / 2 + at / cx);
                let key = TileKey { z: 13, x: (x / CLASS_SIZE) as u32, y: (y / CLASS_SIZE) as u32 };
                classes
                    .entry(key)
                    .or_insert_with(|| build_tile(key, &source).expect("land cover"))
                    .at(x % CLASS_SIZE, y % CLASS_SIZE)
            })
            .collect();
        let dry = |at: usize| class_at[at] != class::WATER && class_at[at] != class::NO_DATA;
        let (wx, wy) = (cx / 2, cy / 2);
        let cell: Vec<bool> = (0..wx * wy)
            .map(|at| {
                let first = at / wx * 2 * cx + at % wx * 2;
                [first, first + 1, first + cx, first + cx + 1].into_iter().filter(|&p| dry(p)).count() >= 2
            })
            .collect();
        let pixel = |lat: f64, lon: f64| {
            let u = (lon + std::f64::consts::PI) / std::f64::consts::TAU;
            let v = 0.5 - (lat.tan() + 1.0 / lat.cos()).ln() / std::f64::consts::TAU;
            [(u * 16384.0 - f64::from(x0)) * PIXELS as f64, (v * 16384.0 - f64::from(y0)) * PIXELS as f64]
        };
        let runways: Vec<[[f64; 2]; 2]> =
            airport.runways.iter().map(|r| [pixel(r.lat, r.lon), pixel(r.end_lat, r.end_lon)]).collect();
        let metres = 40_075_016.686 * airport.runways[0].lat.cos() / 16384.0 / PIXELS as f64;
        let close = |p: [f64; 2]| {
            runways.iter().any(|[a, b]| {
                let (d, e) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let t = ((d[0] * e[0] + d[1] * e[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
                (e[0] - t * d[0]).hypot(e[1] - t * d[1]) * metres <= REACH
            })
        };
        // 0 out of reach, 1 in reach, 2 called water, by WorldCover's pixels.
        let called: Vec<u8> = (0..cx * cy)
            .map(|at| {
                let p = [(at % cx) as f64 * 2.0 + 1.0, (at / cx) as f64 * 2.0 + 1.0];
                if !close(p) {
                    return 0;
                }
                let lat = inverse_mercator_v((f64::from(y0) + p[1] / PIXELS as f64) / 16384.0);
                let lon = (f64::from(x0) + p[0] / PIXELS as f64) / 16384.0 * std::f64::consts::TAU
                    - std::f64::consts::PI;
                if surface.sample(lat, lon).surface == TerrainSurface::Water { 2 } else { 1 }
            })
            .collect();
        let to_water = distance(&wet, nx);
        let to_land = distance(&wet.iter().map(|w| !w).collect::<Vec<_>>(), nx);
        // The widest disc of water a pixel lies in, of these across.
        let discs = [25.0, 50.0, 100.0].map(|across: f64| {
            let r = across / 2.0 / metres;
            let middles: Vec<bool> = to_land.iter().map(|&d| d >= r).collect();
            distance(&middles, nx).into_iter().map(|d| d < r).collect::<Vec<bool>>()
        });
        let mut s = Cells::default();
        let km2 = metres * metres / 1e6;
        for at in 0..nx * ny {
            let (i, j) = (at % nx, at / nx);
            let c = j / 2 * cx + i / 2;
            if called[c] == 0 {
                continue;
            }
            s.ground += km2;
            if called[c] != 2 {
                continue;
            }
            let at_cell = |x: usize, y: usize| cell[y * wx + x];
            let (x, y) = (i / 4, j / 4);
            let turns = at_cell(x, y);
            let up = y / (PIXELS / 4) * (PIXELS / 4) + (PIXELS / 4 - 1 - y % (PIXELS / 4));
            for (d, says) in
                s.differs.iter_mut().zip([turns, at_cell(x, up), at_cell((x + 1).min(wx - 1), y), !turns])
            {
                *d += if says == dry(c) { 0.0 } else { km2 };
            }
            let seen = match class_at[c] {
                class::WATER => 0,
                class::WETLAND | class::MANGROVE => 1,
                class::NO_DATA => 2,
                _ => 3,
            };
            s.both[usize::from(wet[at])][seen] += km2;
            if wet[at] {
                let wide = discs.iter().filter(|d| d[at]).count();
                s.width[wide][0] += km2;
                s.lost_fine += if dry(c) { km2 } else { 0.0 };
                if turns {
                    s.lost += km2;
                    s.width[wide][1] += km2;
                    let far = to_land[at] * metres;
                    s.shore[[25.0, 50.0, 100.0].iter().filter(|&&r| far > r).count()] += km2;
                }
            } else if !turns {
                s.stays += km2;
                if to_water[at] * metres > 50.0 {
                    s.stays_far += km2;
                    let key = TileKey { z: 14, x: x0 + (i / PIXELS) as u32, y: y0 + (j / PIXELS) as u32 };
                    let p = [i, j].map(|v| ((v % PIXELS) as f64 + 0.5) / PIXELS as f64);
                    let of = tiles[&key].landcover.iter().find(|f| holds(f, p));
                    let of = of.and_then(|f| f.attributes.class.clone()).unwrap_or_else(|| "none".to_owned());
                    *s.cover.entry(of).or_default() += km2;
                }
            }
        }
        let mut named: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
        for (class, name, x, y) in lines.get(icao).into_iter().flatten() {
            let p = [x - f64::from(x0) * PIXELS as f64, y - f64::from(y0) * PIXELS as f64];
            let (i, j) = (p[0] as usize, p[1] as usize);
            let c = j / 2 * cx + i / 2;
            if called[c] != 2 {
                continue;
            }
            let add = [1, usize::from(dry(c)), usize::from(cell[j / 4 * wx + i / 4])];
            let of = &mut s.lines[usize::from(class != "river" && class != "canal")];
            of.iter_mut().zip(add).for_each(|(a, b)| *a += b);
            if class == "river" || class == "canal" {
                named.entry(name).or_default().iter_mut().zip(add).for_each(|(a, b)| *a += b);
            }
        }
        println!("{}", s.row(&format!("{kind}\t{icao}")));
        for (name, n) in named.iter().filter(|(k, n)| !k.is_empty() && n[0] >= 25) {
            println!("line {kind}\t{icao}\t{name}\t{n:?}");
        }
        sums.entry(kind).or_default().add(&s);
    }
    for (kind, s) in &sums {
        println!("{}", s.row(&format!("ALL {kind}\t")));
    }
}
