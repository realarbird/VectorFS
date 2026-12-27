//! Gates 1 and 8 of docs/design/m8-arctic-terrain.md: a stand-in server, and temporary folders.
use super::super::{TERRARIUM_DIR, terrarium};
use super::*;
use crate::tiles::TILE_SIZE;
use std::sync::OnceLock;

/// A real tile of two surveys in the north of Canada, wholly in the square its header names.
const MIXED: TileKey = TileKey { z: 14, x: 3422, y: 3867 };
const ARCTIC: &str = "pgdc_5m/29_20_2_1_5m_v2.0.tif";
const SHARED: &str = "pgdc_5m/29_20_2_1_5m_v2.0.tif, nrcan_cdem/cdem_dem_077A.tif";
const OTHERS: &str = "nrcan_cdem/cdem_dem_077A.tif";

fn geoid() -> Arc<Geoid> {
    static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
    let bytes = include_bytes!("../../../../public/assets/geoid-egm96-15.pgm");
    GEOID.get_or_init(|| Arc::new(Geoid::parse_pgm(bytes).unwrap())).clone()
}

/// A Terrarium PNG of `height` by row and column.
fn png(height: impl Fn(usize, usize) -> f64) -> Vec<u8> {
    let pixels: Vec<u8> = (0..TILE_SIZE * TILE_SIZE)
        .flat_map(|i| {
            let value = ((height(i / TILE_SIZE, i % TILE_SIZE) + 32_768.0) * 256.0).round() as u32;
            [(value >> 16) as u8, (value >> 8) as u8, value as u8]
        })
        .collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, TILE_SIZE as u32, TILE_SIZE as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    out
}

fn undulation() -> f64 {
    let n = f64::from(1_u32 << MIXED.z);
    let lat = crate::tiles::inverse_mercator_v((f64::from(MIXED.y) + 0.5) / n);
    geoid().sample(lat, std::f64::consts::TAU * (f64::from(MIXED.x) + 0.5) / n - std::f64::consts::PI)
}

/// What the server holds, by zoom, column and row, and what it was asked for.
#[derive(Default)]
struct Server {
    tiles: HashMap<String, (Vec<u8>, Option<String>)>,
    asked: Mutex<Vec<String>>,
    /// Those it doesn't answer for.
    down: Mutex<HashSet<String>>,
}

impl Server {
    /// Flat ground 40 m over the sea: a tile of two surveys, ArcticDEM's its south half, an
    /// ArcticDEM tile to the east and another's to the west, two of both to the south, and none to
    /// the north. Zoom 9 has another survey's.
    fn new() -> Self {
        let arctic = 40.0 + undulation();
        let half = png(|r, _| if r < 128 { 40.0 } else { arctic });
        let mut server = Self::default();
        let [east, west, south, _] = sides(MIXED).map(Option::unwrap);
        let below = sides(south)[2].unwrap();
        for (key, bytes, from) in [
            (MIXED, half, SHARED),
            (east, png(|r, _| if r < 128 { 40.0 } else { arctic }), SHARED),
            (west, png(|_, _| 40.0), OTHERS),
            (south, png(|_, _| arctic), ARCTIC),
            (below, png(|_, q| if q < 100 { 40.0 } else { arctic }), SHARED),
            (ancestor(MIXED, PLAIN_ZOOM), png(|_, _| 40.0), OTHERS),
        ] {
            server.tiles.insert(key.name(), (bytes, Some(from.to_owned())));
        }
        server
    }

    fn ask(&self, url: &str) -> Result<Reply, WorldError> {
        let name = url.split_once("terrarium/").unwrap().1.trim_end_matches(".png").to_owned();
        self.asked.lock().unwrap().push(name.clone());
        if self.down.lock().unwrap().contains(&name) {
            return Err(WorldError::Fetch("no network".into()));
        }
        let (bytes, sources) = self.tiles.get(&name).ok_or(WorldError::NoSuchTile)?;
        Ok(Reply { bytes: bytes.clone(), sources: sources.clone() })
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }

    /// Everything, or nothing, answers from here on.
    fn cut_off(&self, off: bool) {
        *self.down.lock().unwrap() = if off { self.tiles.keys().cloned().collect() } else { HashSet::new() };
    }
}

/// A temporary cache root, removed on drop.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("vfs-north-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn tile(&self, key: TileKey) -> PathBuf {
        self.0.join(TERRARIUM_DIR).join(tile_path(key))
    }

    /// Every file in it, by its path from Terrarium's folder.
    fn files(&self) -> Vec<String> {
        let root = self.0.join(TERRARIUM_DIR);
        let (mut files, mut folders) = (Vec::new(), vec![root.clone()]);
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(path.strip_prefix(&root).unwrap().to_str().unwrap().replace('\\', "/"));
                }
            }
        }
        files.sort();
        files
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The loader as the app has it, over `server` and `folder`.
fn elevation(server: &Arc<Server>, folder: &Folder) -> Elevation {
    let server = server.clone();
    Elevation::new(terrarium(Some(folder.0.clone()), None), geoid(), move |url| server.ask(url))
}

fn names(keys: &[TileKey]) -> Vec<String> {
    keys.iter().map(|key| key.name()).collect()
}

/// Gate 1: outside the two regions, and at zoom 9 and coarser, everything is as it was, whatever
/// the header says. A northern tile with none of ArcticDEM's has the same bits and asks no more.
#[test]
fn gate_1_nothing_else_moves() {
    let ground = |r: usize, q: usize| 1_000.0 + r as f64 * 3.0 - q as f64 * 0.5;
    let places =
        [(43.6, -110.7, 14), (43.6, -110.7, 10), (-65.0, 20.0, 12), (64.0, -22.6, 9), (78.0, 15.0, 6)];
    for (lat, lon, z) in places {
        let key = TileKey::at(f64::to_radians(lat), f64::to_radians(lon), z).unwrap();
        for from in [Some(ARCTIC), Some(SHARED), Some("unreadable"), None] {
            let mut server = Server::default();
            server.tiles.insert(key.name(), (png(ground), from.map(str::to_owned)));
            let (server, folder) = (Arc::new(server), Folder::new());
            let loaded = elevation(&server, &folder).load(key).unwrap();
            let as_it_was = TerrainTile::from_png_mended(key, &png(ground)).unwrap();
            assert_eq!(loaded.content_hash(), as_it_was.content_hash());
            assert_eq!(loaded.source_hash(), as_it_was.source_hash());
            assert_eq!(server.asked(), names(&[key]));
            assert_eq!(folder.files(), names(&[key]), "one file, the tile");
            server.cut_off(true);
            assert_eq!(elevation(&server, &folder).load(key).unwrap().content_hash(), loaded.content_hash());
            assert!(server.asked().is_empty(), "{} is in the cache", key.name());
        }
    }
    let (server, folder) = (Arc::new(Server::new()), Folder::new());
    let west = sides(MIXED)[1].unwrap();
    let loaded = elevation(&server, &folder).load(west).unwrap();
    let as_it_was = TerrainTile::from_png_mended(west, &server.tiles[&west.name()].0).unwrap();
    assert_eq!(loaded.content_hash(), as_it_was.content_hash());
    assert_eq!(server.asked(), names(&[west]));
}

/// By Tarbes-Lourdes, in the lines of black tiles along the prime meridian, and the tile over it.
const BLACK: TileKey = TileKey { z: 14, x: 8191, y: 6007 };
const OVER: TileKey = TileKey { z: 13, x: 4095, y: 3003 };

fn black() -> Vec<u8> {
    png(|_, _| -32_768.0)
}

/// Ground whose slopes tell a tile's four quarters apart.
fn slopes(r: usize, q: usize) -> f64 {
    400.0 + r as f64 * 3.0 - q as f64 * 1.5
}

/// A server with `over` at zoom 13 and a black tile under each of its quarters.
fn with_black_tiles(over: Option<Vec<u8>>) -> Arc<Server> {
    let mut server = Server::default();
    server.tiles.extend(over.map(|over| (OVER.name(), (over, None))));
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let key = TileKey { x: OVER.x * 2 + x, y: OVER.y * 2 + y, ..BLACK };
        server.tiles.insert(key.name(), (black(), None));
    }
    Arc::new(server)
}

/// Gate E7 of docs/design/m8-broken-elevation.md: a black tile is its quarter of the tile over it, by the
/// surface's own reading of that one.
#[test]
fn a_tile_with_no_ground_is_made_from_the_tile_over_it() {
    let (server, folder) = (with_black_tiles(Some(png(slopes))), Folder::new());
    let mut over = crate::surface::SurfaceSnapshot::new(geoid());
    over.insert_tile(Arc::new(TerrainTile::from_png_mended(OVER, &png(slopes)).unwrap())).unwrap();
    let loader = elevation(&server, &folder);
    let place =
        |tile: u32, post: usize| (f64::from(tile) + (post as f64 + 0.5) / TILE_SIZE as f64) / 16_384.0;
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        let key = TileKey { x: OVER.x * 2 + x, y: OVER.y * 2 + y, ..BLACK };
        let made = loader.load(key).unwrap();
        assert_eq!(made.key, key);
        for (i, &height) in made.heights().iter().enumerate() {
            let lat = crate::tiles::inverse_mercator_v(place(key.y, i / TILE_SIZE));
            let lon = std::f64::consts::TAU * place(key.x, i % TILE_SIZE) - std::f64::consts::PI;
            let drawn = over.sample_height(lat, lon).height_msl;
            assert!((f64::from(height) - drawn).abs() < 0.1, "{} post {i}: {height} for {drawn}", key.name());
        }
    }
    let mut asked = server.asked();
    assert_eq!(asked.iter().filter(|name| **name == OVER.name()).count(), 1, "it's in the cache after that");
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), 5);
    assert_eq!(folder.files().len(), 5, "each as the server has it");
    server.cut_off(true);
    assert!(loader.load(BLACK).is_ok(), "and needs no network then");
}

/// Gate E12: the tile over it is mended before its quarter is used.
#[test]
fn a_needle_and_a_hole_over_a_black_tile_arent_in_it() {
    // In the lower right quarter, which is `BLACK`'s: a needle, and a ramp down beside it.
    let broken = |r: usize, q: usize| match (r, q) {
        (180, 200) => 5_000.0,
        (200..=204, 150..=170) => -2_041.0 * (r - 199) as f64,
        _ => slopes(r, q),
    };
    let load =
        |ground: Vec<u8>| elevation(&with_black_tiles(Some(ground)), &Folder::new()).load(BLACK).unwrap();
    let (whole, mended) = (load(png(slopes)), load(png(broken)));
    let off = whole.heights().iter().zip(mended.heights()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    assert!(off > 0.0, "the two are there to be mended");
    assert!(off < 15.0, "{off} m, over 5 rows of ground 3 m apart");
}

/// With nothing over it to be made from a black tile has failed, as it would have, and it comes once that's here.
/// At any other zoom it's never made from another.
#[test]
fn a_black_tile_with_nothing_over_it_has_failed() {
    let folder = Folder::new();
    assert!(matches!(elevation(&with_black_tiles(None), &folder).load(BLACK), Err(WorldError::NoSuchTile)));
    assert!(matches!(
        elevation(&with_black_tiles(Some(black())), &Folder::new()).load(BLACK),
        Err(WorldError::NoGround)
    ));
    let server = with_black_tiles(Some(png(slopes)));
    server.down.lock().unwrap().insert(OVER.name());
    let loader = elevation(&server, &folder);
    assert!(matches!(loader.load(BLACK), Err(WorldError::Fetch(_))));
    server.cut_off(false);
    assert!(loader.load(BLACK).is_ok());

    let mut server = Server::default();
    let coarse = ancestor(BLACK, 12);
    server.tiles.insert(OVER.name(), (black(), None));
    server.tiles.insert(coarse.name(), (png(slopes), None));
    let server = Arc::new(server);
    assert!(matches!(elevation(&server, &Folder::new()).load(OVER), Err(WorldError::NoGround)));
    assert_eq!(server.asked(), names(&[OVER]));
}

/// Any other failure stays one: a tile the server hasn't, one it doesn't answer for and one that's
/// damaged aren't made from the tile over them, which isn't asked for either.
#[test]
fn only_a_tile_with_no_ground_is_made_from_the_tile_over_it() {
    let mut server = Server::default();
    let [absent, down, damaged] = [0, 1, 2].map(|x| TileKey { x: BLACK.x - 2 * x, ..BLACK });
    let ground = png(slopes);
    for key in [absent, down, damaged] {
        server.tiles.insert(ancestor(key, 13).name(), (ground.clone(), None));
    }
    server.tiles.insert(down.name(), (ground.clone(), None));
    server.tiles.insert(damaged.name(), (ground[..ground.len() / 2].to_vec(), None));
    server.down.lock().unwrap().insert(down.name());
    let server = Arc::new(server);
    let loader = elevation(&server, &Folder::new());
    assert!(matches!(loader.load(absent), Err(WorldError::NoSuchTile)));
    assert!(matches!(loader.load(down), Err(WorldError::Fetch(_))));
    assert!(matches!(loader.load(damaged), Err(WorldError::Png(_))));
    assert_eq!(server.asked(), names(&[absent, down, damaged]));
}

/// Gate 8: a cached tile that doesn't say what it's made from.
#[test]
fn gate_8_a_cached_tile_without_its_sources_is_fetched_again() {
    let south = sides(MIXED)[2].unwrap();
    let (server, folder) = (Arc::new(Server::new()), Folder::new());
    let kept = |bytes: &[u8]| {
        std::fs::create_dir_all(folder.tile(south).parent().unwrap()).unwrap();
        std::fs::write(folder.tile(south), bytes).unwrap();
    };
    kept(&server.tiles[&south.name()].0);
    server.cut_off(true);
    assert!(elevation(&server, &folder).load(south).is_err(), "not used with no network");
    server.cut_off(false);
    server.asked();
    let loaded = elevation(&server, &folder).load(south).unwrap();
    assert_eq!(server.asked(), names(&[south]));
    assert!((loaded.heights()[0] - 40.0).abs() < 0.5, "over the sea: {}", loaded.heights()[0]);
    assert_eq!(std::fs::read_to_string(beside(&folder.tile(south))).unwrap(), ARCTIC);
    assert_eq!(folder.files(), [south.name(), south.name() + ".from"]);
    // And then it's in the cache like any other.
    server.cut_off(true);
    assert_eq!(elevation(&server, &folder).load(south).unwrap().content_hash(), loaded.content_hash());
    // One whose sources were cut short is no better than one without.
    std::fs::write(beside(&folder.tile(south)), "pgdc_5m/29_20").unwrap();
    assert!(elevation(&server, &folder).load(south).is_err());
    server.cut_off(false);
    assert_eq!(elevation(&server, &folder).load(south).unwrap().content_hash(), loaded.content_hash());
}

/// Gate 8: a header that doesn't parse, or isn't there.
#[test]
fn gate_8_a_tile_that_does_not_say_what_it_is_made_from_is_not_used() {
    let south = sides(MIXED)[2].unwrap();
    for from in [None, Some(""), Some("pgdc_5m/29_20"), Some("ArcticDEM")] {
        let mut server = Server::new();
        server.tiles.get_mut(&south.name()).unwrap().1 = from.map(str::to_owned);
        let (server, folder) = (Arc::new(server), Folder::new());
        let elevation = elevation(&server, &folder);
        for _ in 0..3 {
            assert!(elevation.load(south).is_err(), "{from:?}");
            assert!(elevation.warned.load(Ordering::Relaxed));
        }
        assert!(elevation.load(MIXED).is_err(), "nor is one that needs it");
        assert!(!folder.files().iter().any(|file| file.starts_with(&south.name())), "nor kept");
    }
}

/// Gate 8: a shared tile waits for its zoom 9 tile and all its neighbors, and has the same bits
/// whatever came first.
#[test]
fn gate_8_a_shared_tile_is_missing_until_all_it_needs_is_here_and_then_the_same() {
    let (server, folder) = (Arc::new(Server::new()), Folder::new());
    let whole = elevation(&server, &folder).load(MIXED).unwrap();
    for (i, h) in whole.heights().iter().enumerate() {
        assert!((h - 40.0).abs() < 0.5, "post {i} is {h}");
    }
    // It's known by what it holds, not by the bytes it came from.
    let by_its_heights = TerrainTile::from_heights(MIXED, whole.heights().to_vec()).unwrap();
    assert_eq!(whole.content_hash(), by_its_heights.content_hash());
    let as_it_came = TerrainTile::from_png_mended(MIXED, &server.tiles[&MIXED.name()].0).unwrap();
    assert_ne!(whole.content_hash(), as_it_came.content_hash());
    assert_eq!(whole.source_hash(), as_it_came.source_hash());
    let mut asked = server.asked();
    asked.sort();
    let [east, west, south, north] = sides(MIXED).map(Option::unwrap);
    let over = ancestor(MIXED, PLAIN_ZOOM);
    let needs = [over, east, west, south, north];
    let mut expected = names(&[MIXED, over, east, west, south, north]);
    expected.sort();
    assert_eq!(asked, expected, "each of them once");

    for missing in needs {
        let folder = Folder::new();
        server.down.lock().unwrap().insert(missing.name());
        let elevation = elevation(&server, &folder);
        assert!(elevation.load(MIXED).is_err(), "without {}", missing.name());
        server.cut_off(false);
        assert_eq!(elevation.load(MIXED).unwrap().content_hash(), whole.content_hash());
    }
    // Its neighbors can need the zoom 9 tile too. One whose neighbors don't still waits for it.
    let below = sides(south)[2].unwrap();
    assert!(!sides(below).into_iter().flatten().any(|key| [MIXED, east].contains(&key)));
    let (folder, over) = (Folder::new(), ancestor(below, PLAIN_ZOOM));
    server.down.lock().unwrap().insert(over.name());
    assert!(elevation(&server, &folder).load(below).is_err(), "without {}", over.name());
    server.cut_off(false);
    assert!(elevation(&server, &folder).load(below).is_ok());
    // Whichever of them had been wanted themselves first, and in either order.
    for first in 0..32 {
        for backward in [false, true] {
            let mut loads: Vec<TileKey> = needs
                .into_iter()
                .enumerate()
                .filter(|(i, _)| first >> i & 1 == 1)
                .map(|(_, key)| key)
                .collect();
            if backward {
                loads.reverse();
            }
            let folder = Folder::new();
            let elevation = elevation(&server, &folder);
            for key in loads {
                assert_eq!(elevation.load(key).is_err(), key == north, "the server has no {}", north.name());
            }
            assert_eq!(elevation.load(MIXED).unwrap().content_hash(), whole.content_hash(), "{first:05b}");
        }
    }
}

/// Four workers at once ask for each tile once, and make what one would.
#[test]
fn workers_share_what_they_fetch() {
    let server = Arc::new(Server::new());
    let keys = {
        let [east, west, south, _] = sides(MIXED).map(Option::unwrap);
        [MIXED, east, west, south, ancestor(MIXED, PLAIN_ZOOM)]
    };
    let alone = Folder::new();
    let one = elevation(&server, &alone);
    let expected = keys.map(|key| one.load(key).unwrap().content_hash().to_owned());
    for _ in 0..20 {
        server.asked();
        let folder = Folder::new();
        let elevation = elevation(&server, &folder);
        std::thread::scope(|scope| {
            for (key, expected) in keys.iter().zip(&expected) {
                let elevation = &elevation;
                scope.spawn(move || assert_eq!(elevation.load(*key).unwrap().content_hash(), expected));
            }
        });
        // The server has no tile for some of the neighbors, and that isn't kept in the cache.
        let mut asked = server.asked();
        asked.retain(|name| server.tiles.contains_key(name));
        let all = asked.len();
        asked.sort();
        asked.dedup();
        assert_eq!(asked.len(), all, "{asked:?}");
        assert_eq!(folder.files().iter().filter(|f| f.ends_with(".partial")).count(), 0);
    }
}

#[test]
fn a_tile_s_neighbors_wrap_at_the_date_line_and_stop_at_the_poles() {
    let of = |x, y| sides(TileKey { z: 10, x, y }).map(|side| side.map(|k| (k.x, k.y)));
    assert_eq!(of(0, 5), [Some((1, 5)), Some((1023, 5)), Some((0, 6)), Some((0, 4))]);
    assert_eq!(of(1023, 0), [Some((0, 0)), Some((1022, 0)), Some((1023, 1)), None]);
    assert_eq!(of(7, 1023), [Some((8, 1023)), Some((6, 1023)), None, Some((7, 1022))]);
}

#[test]
fn a_memory_forgets_the_oldest() {
    let memory = Memory::new(3);
    let key = |x| TileKey { z: 14, x, y: 0 };
    for x in 0..5 {
        memory.keep(key(x), x);
        memory.keep(key(x), x + 10);
    }
    assert_eq!([0, 1, 2, 3, 4].map(|x| memory.get(key(x))), [None, None, Some(12), Some(13), Some(14)]);
}

/// Gate 9: what a northern tile costs over decoding it, on the tiles gate 4 fetched
/// (`tests/arctic.rs`). `cargo test --release -p vfs-world --lib -- --ignored --nocapture gate_9`,
/// with nothing else running.
#[test]
#[ignore = "a timing, for a release build with nothing else running, after tests/arctic.rs"]
fn gate_9_what_it_costs() {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.cache/arctic-gates"));
    let elevation =
        Elevation::new(terrarium(Some(root.clone()), None), geoid(), |_| Err(WorldError::NoSuchTile));
    // The least of five goes, milliseconds, and what it made.
    fn timed<T>(mut make: impl FnMut() -> T) -> (f64, T) {
        let mut go = || {
            let began = std::time::Instant::now();
            let made = make();
            (began.elapsed().as_secs_f64() * 1e3, made)
        };
        (0..4).fold(go(), |least, _| {
            let next = go();
            if next.0 < least.0 { next } else { least }
        })
    }
    let mut most = [(0.0, String::new()), (0.0, String::new()), (0.0, String::new())];
    let mut all = [Vec::new(), Vec::new(), Vec::new()];
    let mut note = |kind: usize, ms: f64, key: TileKey| {
        all[kind].push(ms);
        if ms > most[kind].0 {
            most[kind] = (ms, key.name());
        }
    };
    let fixture = include_str!("../../tests/fixtures/arctic.tsv").lines();
    let names = fixture.filter_map(|line| line.strip_prefix("tile\t").or(line.strip_prefix("pair\t")));
    let names = names.flat_map(|line| line.split('\t')).filter(|name| name.contains('/'));
    let keys: HashSet<TileKey> = names
        .map(|name| {
            let part: Vec<u32> = name.split('/').map(|n| n.parse().unwrap()).collect();
            TileKey { z: part[0] as u8, x: part[1], y: part[2] }
        })
        .collect();
    for key in keys {
        let bytes = std::fs::read(root.join(TERRARIUM_DIR).join(tile_path(key))).unwrap();
        let (plain, _) = timed(|| TerrainTile::from_png_mended(key, &bytes).unwrap());
        // Its neighbors are judged and its zoom 9 tile is read by the first go.
        let (whole, _) = timed(|| elevation.load(key).unwrap());
        let shared = elevation.fetched(key).unwrap().sources.shared();
        note(usize::from(!shared), whole - plain, key);
        if shared {
            for side in sides(key).into_iter().flatten().filter(|side| possible(*side)) {
                let Ok(theirs) = elevation.fetched(side) else { continue };
                let over = theirs.sources.shared().then(|| elevation.plain(side).unwrap());
                let (ms, _) = timed(|| {
                    elevation.fetched(side).unwrap().answer(&elevation.geoid, over.as_deref()).unwrap()
                });
                note(2, ms, side);
            }
        }
    }
    for (kind, (all, most)) in ["shared", "other", "a neighbor"].iter().zip(all.iter_mut().zip(&most)) {
        all.sort_by(f64::total_cmp);
        let at = |share: f64| all[((all.len() - 1) as f64 * share) as usize];
        println!(
            "{kind}: {} tiles, middle {:.2} ms, nine tenths {:.2}, most {:.2} at {}",
            all.len(),
            at(0.5),
            at(0.9),
            most.0,
            most.1
        );
    }
    assert!(most[0].0 <= 8.0 && most[1].0 <= 2.0 && most[2].0 <= 8.0);
}

/// Gate E9 of docs/design/m8-broken-elevation.md: `VFS_PITS_CACHE` is a cache root with `BLACK`, the tile over it and
/// the one west of it, which has ground.
#[test]
#[ignore = "a timing, for a release build with nothing else running: reads VFS_PITS_CACHE"]
fn what_a_black_tile_costs() {
    let root = PathBuf::from(std::env::var_os("VFS_PITS_CACHE").expect("set VFS_PITS_CACHE"));
    let elevation = Elevation::new(terrarium(Some(root), None), geoid(), |_| Err(WorldError::NoSuchTile));
    let good = TileKey { x: BLACK.x - 1, ..BLACK };
    let mut best = [f64::INFINITY; 2];
    for _ in 0..40 {
        for (best, key) in best.iter_mut().zip([good, BLACK]) {
            let began = std::time::Instant::now();
            assert_eq!(elevation.load(key).unwrap().key, key);
            *best = best.min(began.elapsed().as_secs_f64() * 1_000.0);
        }
    }
    println!("one with ground {:.2} ms, a black one {:.2} ms", best[0], best[1]);
}
