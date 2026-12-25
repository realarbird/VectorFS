//! What the elevation tiles say about each candidate runway: a line fitted along it, and the
//! height its threshold needs for the ground before it to leave a final clear. It's kept beside
//! the database, so that can be rebuilt without some 34,000 tiles.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use vfs_world::geoid::Geoid;
use vfs_world::seed::Network;
use vfs_world::stream::{TERRARIUM_URL, tile_path};
use vfs_world::tiles::{TILE_SIZE, TerrainTile, TileKey, inverse_mercator_v, mercator_u, mercator_v};
use vfs_world::vfs_core::fdlibm::oracle as math;
use vfs_world::vfs_core::math::DEG;

use super::rules::{Candidate, nearest, wrap};

const ALONG_ZOOM: u8 = 12;
const FINAL_ZOOM: u8 = 10;
/// The zoom under the wheels.
const NEAR_ZOOM: u8 = 14;
const ALONG_STEP_M: f64 = 30.0;
const FINAL_STEP_M: f64 = 200.0;
const NAUTICAL_MILE_M: f64 = 1_852.0;
/// The clear surface under a final: half the glide path, and never less than this.
const CLEAR_SLOPE: f64 = 1.5 * DEG;
const CLEAR_LEAST_M: f64 = 15.0;
const BEYOND_START_M: f64 = 600.0;
/// ArcticDEM's name in the header that says what a tile was made from, and how far south it's
/// looked for. Its heights are over the ellipsoid, and every other source's are over the sea.
const ARCTIC: &str = "pgdc_5m";
/// The seabed's, which gives a tile no ground.
const SEABED: &str = "etopo1";
const ARCTIC_LATITUDE: f64 = 48.0;
const MADE_FROM: &str = "x-amz-meta-x-imagery-sources";
const WORKERS: usize = 4;
const FETCHERS: usize = 24;

/// One runway's ground, metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    /// The fitted line's height at each end.
    pub ends: [f64; 2],
    /// Nine tenths of the samples lie within this of it.
    pub rough: f64,
    /// Whether it's on ArcticDEM's heights, which are over the ellipsoid: its zoom 12 tiles hold
    /// them, and for a runway with no stated heights to judge by, so do both its zoom 14 ones.
    pub arctic: bool,
    /// By end, the least threshold height over the sea that clears 1, 2 and 3 NM of final.
    pub needs: [[f64; 3]; 2],
}

pub type GroundTable = BTreeMap<(String, String), Ground>;

/// The table as CSV, by ident and runway.
pub fn write(table: &GroundTable) -> String {
    let mut out = String::new();
    for ((ident, runway), g) in table {
        let mut cells = vec![ident.clone(), runway.clone()];
        cells.extend([g.ends[0], g.ends[1], g.rough].map(|v| format!("{v:.2}")));
        cells.push(u8::from(g.arctic).to_string());
        cells.extend(g.needs.iter().flatten().map(|v| format!("{v:.2}")));
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

pub fn read(text: &str) -> Result<GroundTable, String> {
    text.lines()
        .map(|line| {
            let bad = || format!("a ground row that doesn't read: {line}");
            let cells: Vec<&str> = line.split(',').collect();
            let [ident, runway, numbers @ ..] = cells.as_slice() else { return Err(bad()) };
            let v: Vec<f64> =
                numbers.iter().map(|n| n.parse()).collect::<Result<_, _>>().map_err(|_| bad())?;
            let [a, b, rough, arctic, n @ ..] = v.as_slice() else { return Err(bad()) };
            let [n1, n2, n3, f1, f2, f3] = *n else { return Err(bad()) };
            let ground = Ground {
                ends: [*a, *b],
                rough: *rough,
                arctic: *arctic != 0.0,
                needs: [[n1, n2, n3], [f1, f2, f3]],
            };
            Ok((((*ident).to_owned(), (*runway).to_owned()), ground))
        })
        .collect()
}

/// A point `along` metres from a runway's first end, on its line.
fn at(r: &Candidate, along: f64) -> (f64, f64) {
    let [p, q] = r.ends;
    let t = along / r.length;
    ((p[0] + (q[0] - p[0]) * t) * DEG, wrap(p[1] + wrap(q[1] - p[1]) * t) * DEG)
}

fn along_samples(r: &Candidate) -> usize {
    (nearest(r.length / ALONG_STEP_M) as usize).max(4)
}

/// The final's distances out, and where each is along the runway for end 0 and 1.
fn final_distances() -> impl Iterator<Item = f64> {
    (1..=30).map(|i| f64::from(i) * FINAL_STEP_M)
}

fn before(r: &Candidate, end: usize, distance: f64) -> f64 {
    if end == 0 { -distance } else { r.length + distance }
}

/// The four pixels round a point at a zoom, and their weights.
fn pixels(lat: f64, lon: f64, zoom: u8) -> [(TileKey, usize, f64); 4] {
    let n = 1_i64 << zoom;
    let size = n * TILE_SIZE as i64;
    let x = mercator_u(lon) * size as f64 - 0.5;
    let y = mercator_v(lat) * size as f64 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (x - x0, y - y0);
    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| {
        let px = (x0 as i64 + dx).rem_euclid(size);
        let py = (y0 as i64 + dy).clamp(0, size - 1);
        let key = TileKey { z: zoom, x: (px / 256) as u32, y: (py / 256) as u32 };
        let weight = (if dx == 0 { 1.0 - tx } else { tx }) * (if dy == 0 { 1.0 - ty } else { ty });
        (key, (py % 256 * 256 + px % 256) as usize, weight)
    })
}

/// Every point looked at for a runway, with its zoom.
fn points(r: &Candidate) -> Vec<(f64, f64, u8)> {
    let n = along_samples(r);
    let mut points: Vec<_> = (0..=n)
        .map(|i| at(r, r.length * i as f64 / n as f64))
        .map(|(lat, lon)| (lat, lon, ALONG_ZOOM))
        .collect();
    for end in 0..2 {
        points.extend(final_distances().map(|d| at(r, before(r, end, d))).map(|(a, b)| (a, b, FINAL_ZOOM)));
    }
    points
}

/// The line through heights evenly spaced from 0 to 1 with the least absolute error, by
/// reweighted least squares, and the error nine tenths are within.
fn fit(heights: &[f64]) -> ([f64; 2], f64) {
    let last = (heights.len() - 1) as f64;
    let mut weights = vec![1.0; heights.len()];
    let (mut line, mut errors) = ([0.0; 2], vec![0.0; heights.len()]);
    for _ in 0..25 {
        // The normal equations for a height at each end.
        let (mut aa, mut ab, mut bb, mut ay, mut by) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for (i, (&y, &w)) in heights.iter().zip(&weights).enumerate() {
            let b = i as f64 / last;
            let a = 1.0 - b;
            aa += w * a * a;
            ab += w * a * b;
            bb += w * b * b;
            ay += w * a * y;
            by += w * b * y;
        }
        let det = aa * bb - ab * ab;
        line = [(ay * bb - by * ab) / det, (by * aa - ay * ab) / det];
        for (i, &y) in heights.iter().enumerate() {
            let b = i as f64 / last;
            errors[i] = (y - ((1.0 - b) * line[0] + b * line[1])).abs();
            weights[i] = 1.0 / errors[i].max(0.5);
        }
    }
    errors.sort_unstable_by(f64::total_cmp);
    let place = 0.9 * last;
    let below = place.floor() as usize;
    let above = (below + 1).min(errors.len() - 1);
    (line, errors[below] + (errors[above] - errors[below]) * (place - below as f64))
}

type Tiles<'a> = dyn FnMut(TileKey) -> Result<Arc<TerrainTile>, String> + 'a;

fn height(tiles: &mut Tiles, (lat, lon): (f64, f64), zoom: u8) -> Result<f64, String> {
    pixels(lat, lon, zoom)
        .into_iter()
        .try_fold(0.0, |sum, (key, pixel, weight)| Ok(sum + weight * f64::from(tiles(key)?.heights()[pixel])))
}

/// Whose heights a tile holds, by the header that says what it was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Made {
    /// Over the sea.
    Sea,
    /// ArcticDEM's alone.
    Arctic,
    /// ArcticDEM's in places, and another's in others. The header doesn't say which are where.
    Mixed,
}

fn made(header: Option<&str>) -> Made {
    let header = header.unwrap_or_default();
    let mut lands = header.split(',').map(str::trim).filter(|s| !s.is_empty() && !s.starts_with(SEABED));
    match (header.contains(ARCTIC), lands.all(|s| s.starts_with(ARCTIC))) {
        (false, _) => Made::Sea,
        (true, true) => Made::Arctic,
        (true, false) => Made::Mixed,
    }
}

/// How far a tile's ground can be over the sea above what it reads, where the geoid is `geoid`
/// over the ellipsoid. A mixed tile's is taken as whichever is higher.
fn over_the_sea(made: Made, geoid: f64) -> f64 {
    match made {
        Made::Sea => 0.0,
        Made::Arctic => -geoid,
        Made::Mixed => (-geoid).max(0.0),
    }
}

fn measure(
    r: &Candidate,
    arctic: bool,
    tiles: &mut Tiles,
    lift: &dyn Fn(TileKey, (f64, f64)) -> f64,
) -> Result<Ground, String> {
    let n = along_samples(r);
    let heights: Vec<f64> = (0..=n)
        .map(|i| height(tiles, at(r, r.length * i as f64 / n as f64), ALONG_ZOOM))
        .collect::<Result<_, _>>()?;
    let (ends, rough) = fit(&heights);
    let mut needs = [[f64::NEG_INFINITY; 3]; 2];
    for (end, needs) in needs.iter_mut().enumerate() {
        for d in final_distances() {
            let clear = (d * math::tan(CLEAR_SLOPE)).max(CLEAR_LEAST_M);
            let spot = at(r, before(r, end, d));
            let lift: f64 = pixels(spot.0, spot.1, FINAL_ZOOM)
                .into_iter()
                .map(|(key, _, weight)| weight * lift(key, spot))
                .sum();
            let need = height(tiles, spot, FINAL_ZOOM)? + lift - clear;
            for (miles, needs) in needs.iter_mut().enumerate() {
                if d <= (miles + 1) as f64 * NAUTICAL_MILE_M + BEYOND_START_M {
                    *needs = needs.max(need);
                }
            }
        }
    }
    Ok(Ground { ends, rough, arctic, needs })
}

/// The tile under each of a runway's ends, in the far north. Whether the runway is raised is
/// decided by them.
fn northern(r: &Candidate, zoom: u8) -> impl Iterator<Item = TileKey> + '_ {
    r.ends
        .iter()
        .filter(|end| end[0] > ARCTIC_LATITUDE)
        .filter_map(move |end| TileKey::at(end[0] * DEG, end[1] * DEG, zoom).ok())
}

/// Whether a runway's stated heights can say which its ground's are over.
fn judged(r: &Candidate) -> bool {
    r.stated_heights.iter().all(Option::is_some)
}

/// Whether a runway is on ArcticDEM's heights, by what its tiles were made from. A zoom 12 tile
/// covers some 5 km, so it can name ArcticDEM for ground that isn't the runway's.
fn on_arctic(r: &Candidate, made_from: impl Fn(TileKey) -> Made) -> bool {
    let its = |key| made_from(key) != Made::Sea;
    northern(r, ALONG_ZOOM).any(its) && (judged(r) || northern(r, NEAR_ZOOM).all(its))
}

/// Whether a tile's north edge is far enough north to hold ArcticDEM's heights.
fn reaches_north(key: TileKey) -> bool {
    inverse_mercator_v(f64::from(key.y) / f64::from(1_u32 << key.z)) > ARCTIC_LATITUDE * DEG
}

/// Runs `job` on each item over `threads` threads; the first error stops them.
fn each<T: Sync>(
    items: &[T],
    threads: usize,
    job: impl Fn(&T) -> Result<(), String> + Sync,
) -> Result<(), String> {
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Err(e) = job(item) {
                        next.store(items.len(), Ordering::Relaxed);
                        failed.lock().expect("no panic").get_or_insert(e);
                    }
                }
            });
        }
    });
    failed.into_inner().expect("no panic").map_or(Ok(()), Err)
}

/// Every candidate's ground from the tiles in `folder` (`<z>/<x>/<y>`, as the app's cache keeps
/// them), fetching what isn't there. `folder/made-from.json` keeps what the northern tiles were
/// made from, which only their HTTP headers say.
pub fn survey(candidates: &[Candidate], folder: &Path, geoid: &Geoid) -> Result<GroundTable, String> {
    let network = Network::default();
    let mut wanted = BTreeSet::new();
    for r in candidates {
        for (lat, lon, zoom) in points(r) {
            wanted.extend(pixels(lat, lon, zoom).map(|(key, ..)| key));
        }
    }
    let url = |key: &TileKey| {
        TERRARIUM_URL
            .replace("{z}", &key.z.to_string())
            .replace("{x}", &key.x.to_string())
            .replace("{y}", &key.y.to_string())
    };
    let missing: Vec<TileKey> =
        wanted.iter().copied().filter(|key| !folder.join(tile_path(*key)).exists()).collect();
    eprintln!("ground: {} tiles, {} to fetch", wanted.len(), missing.len());
    each(&missing, FETCHERS, |key| {
        let bytes = network.fetch(&url(key), None).map_err(|e| format!("{}: {e}", key.name()))?;
        let path = folder.join(tile_path(*key));
        let part = path.with_extension("part");
        fs::create_dir_all(path.parent().expect("a tile's folder"))
            .and_then(|()| fs::write(&part, bytes))
            .and_then(|()| fs::rename(&part, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    })?;

    let kept = folder.join("made-from.json");
    let headers: BTreeMap<String, Option<String>> =
        fs::read(&kept).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let headers = Mutex::new(headers);
    let learn = |ask: BTreeSet<TileKey>| {
        let known = |key: &TileKey| headers.lock().expect("no panic").contains_key(&key.name());
        let ask: Vec<TileKey> = ask.into_iter().filter(|key| !known(key)).collect();
        each(&ask, FETCHERS, |key| {
            let said = network.header_of(&url(key), MADE_FROM).map_err(|e| format!("{}: {e}", key.name()))?;
            headers.lock().expect("no panic").insert(key.name(), said);
            Ok(())
        })
    };
    let finals = wanted.iter().copied().filter(|key| key.z == FINAL_ZOOM && reaches_north(*key));
    learn(candidates.iter().flat_map(|r| northern(r, ALONG_ZOOM)).chain(finals).collect())?;
    let near = |r: &Candidate| {
        let headers = headers.lock().expect("no panic");
        let made_from = |key: TileKey| made(headers.get(&key.name()).and_then(Option::as_deref));
        let look = !judged(r) && northern(r, ALONG_ZOOM).any(|key| made_from(key) != Made::Sea);
        look.then(|| northern(r, NEAR_ZOOM).collect::<Vec<_>>()).unwrap_or_default()
    };
    learn(candidates.iter().flat_map(near).collect())?;
    let headers = headers.into_inner().expect("no panic");
    fs::write(&kept, serde_json::to_string(&headers).expect("strings are JSON"))
        .map_err(|e| format!("{}: {e}", kept.display()))?;
    let made_from = |key: TileKey| made(headers.get(&key.name()).and_then(Option::as_deref));
    let lift = |key: TileKey, (lat, lon): (f64, f64)| match made_from(key) {
        Made::Sea => 0.0,
        other => over_the_sea(other, geoid.sample(lat, lon)),
    };

    // Neighbors are taken together, so a worker's few tiles serve many runways.
    let mut order: Vec<&Candidate> = candidates.iter().collect();
    order.sort_by_key(|r| (r.ends[0][0].floor() as i32, r.ends[0][1].floor() as i32, r.key()));
    let batches: Vec<&[&Candidate]> = order.chunks(100).collect();
    let table = Mutex::new(GroundTable::new());
    each(&batches, WORKERS, |batch| {
        let mut held: HashMap<TileKey, Arc<TerrainTile>> = HashMap::new();
        let mut tiles = |key: TileKey| {
            if let Some(tile) = held.get(&key) {
                return Ok(tile.clone());
            }
            let path = folder.join(tile_path(key));
            let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let tile =
                TerrainTile::from_png_mended(key, &bytes).map_err(|e| format!("{}: {e}", key.name()))?;
            let tile = Arc::new(tile);
            held.insert(key, tile.clone());
            Ok(tile)
        };
        for r in *batch {
            let ground = measure(r, on_arctic(r, made_from), &mut tiles, &lift)?;
            table.lock().expect("no panic").insert(r.key(), ground);
        }
        Ok(())
    })?;
    // As it reads back, so a table just made and one just read give the same database.
    read(&write(&table.into_inner().expect("no panic")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_isnt_pulled_by_a_few_trees() {
        let mut heights: Vec<f64> = (0..=40).map(|i| 100.0 + 0.5 * f64::from(i)).collect();
        for tree in [3, 4, 20, 33] {
            heights[tree] += 25.0;
        }
        let ([a, b], rough) = fit(&heights);
        assert!((a - 100.0).abs() < 0.2 && (b - 120.0).abs() < 0.2, "{a} {b}");
        assert!(rough < 0.5, "{rough}");
    }

    #[test]
    fn a_ground_table_reads_back() {
        let ground = Ground {
            ends: [-3.25, 1200.5],
            rough: 0.75,
            arctic: true,
            needs: [[1.0, 2.0, 3.5], [-20.0, -15.25, 0.0]],
        };
        let table: GroundTable = [(("00AN".to_owned(), "03/21".to_owned()), ground)].into();
        assert_eq!(read(&write(&table)).unwrap(), table);
        assert!(read("00AN,03/21,1.0").is_err());
    }

    /// Keflavík's zoom 10 tile is over the sea and its zoom 12 one isn't: the geoid comes off the
    /// one alone.
    #[test]
    fn the_geoid_comes_off_arcticdem_alone() {
        let arctic = "pgdc_5m/14_51_2_2_5m_v2.0.tif, pgdc_5m/14_51_2_1_5m_v2.0.tif";
        for (header, whose, iceland, nunavut) in [
            (None, Made::Sea, 0.0, 0.0),
            (Some("eudem/a.tif, gmted/b.tif, etopo1/c.tif"), Made::Sea, 0.0, 0.0),
            (Some(arctic), Made::Arctic, -65.0, 49.0),
            (Some("pgdc_5m/a.tif, etopo1/c.tif"), Made::Arctic, -65.0, 49.0),
            (Some("nrcan_cdem/a.tif, pgdc_5m/b.tif"), Made::Mixed, 0.0, 49.0),
        ] {
            assert_eq!(made(header), whose, "{header:?}");
            assert_eq!([over_the_sea(whose, 65.0), over_the_sea(whose, -49.0)], [iceland, nunavut]);
        }
    }

    /// Kymi's zoom 12 tile names ArcticDEM, and the zoom 14 ones under its runway don't.
    #[test]
    fn a_runway_isnt_raised_for_ground_that_isnt_its_own() {
        let mut kymi = Candidate::blank();
        kymi.ends = [[60.578102, 26.892143], [60.570801, 26.8965]];
        let whose = |coarse: Made, near: [Made; 2]| {
            move |key: TileKey| match (key.z, key.y) {
                (ALONG_ZOOM, _) => coarse,
                (NEAR_ZOOM, 4704) => near[0],
                (NEAR_ZOOM, _) => near[1],
                _ => panic!("{key:?}"),
            }
        };
        let rows: Vec<u32> = northern(&kymi, NEAR_ZOOM).map(|key| key.y).collect();
        assert_eq!(rows, [4704, 4705]);
        use Made::{Arctic, Mixed, Sea};
        for (coarse, near, by_tiles, by_heights) in [
            (Mixed, [Sea, Sea], false, true),
            (Mixed, [Sea, Arctic], false, true),
            (Mixed, [Mixed, Arctic], true, true),
            (Arctic, [Arctic, Arctic], true, true),
            (Sea, [Arctic, Arctic], false, false),
        ] {
            kymi.stated_heights = [None, Some(61.0)];
            assert_eq!(on_arctic(&kymi, whose(coarse, near)), by_tiles, "{coarse:?} {near:?}");
            // With both heights stated, they decide it later.
            kymi.stated_heights = [Some(61.0); 2];
            assert_eq!(on_arctic(&kymi, whose(coarse, near)), by_heights, "{coarse:?} {near:?}");
        }
    }

    #[test]
    fn pixels_wrap_at_the_antimeridian_and_weigh_one() {
        let got = pixels(0.3, std::f64::consts::PI - 1e-9, 10);
        let xs: BTreeSet<u32> = got.iter().map(|(key, ..)| key.x).collect();
        assert_eq!(xs, [0, 1023].into());
        assert!((got.iter().map(|(_, _, w)| w).sum::<f64>() - 1.0).abs() < 1e-12);
    }
}
