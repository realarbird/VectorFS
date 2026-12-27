//! Gates 2 and 3 of docs/design/m8-arctic-terrain.md, and the parts they stand on.
use super::*;

/// A geoid that's `height` everywhere, metres, by the real one's file format.
fn level(height: f64) -> Geoid {
    let mut file = b"P5\n# Offset -108\n# Scale 0.003\n1440 721\n65535\n".to_vec();
    let value = ((height + 108.0) / 0.003).round() as u16;
    file.extend((0..1440 * 721).flat_map(|_| value.to_be_bytes()));
    Geoid::parse_pgm(&file).unwrap()
}

fn egm96() -> Geoid {
    Geoid::parse_pgm(include_bytes!("../../../../public/assets/geoid-egm96-15.pgm")).unwrap()
}

/// How many of a tile's posts lie in one named square, over the tile and along four of its rows, by
/// Snyder's formulas in another program. The tiles run from Iceland round to the Aleutians, and the
/// zooms from 10 to 14.
#[test]
fn a_named_square_lies_where_the_polar_grid_puts_it() {
    let far = [
        ((14, 7330, 4454), "14_54_1_1", 49_919, [133, 174, 216, 256]),
        ((13, 6731, 1701), "59_47_1_2", 42_641, [211, 181, 152, 122]),
        ((12, 1442, 436), "30_39_2_2", 42_450, [184, 172, 160, 147]),
        ((11, 456, 525), "25_19_1_1", 42_940, [81, 141, 201, 201]),
        ((10, 1011, 246), "59_25_1_1", 47_446, [256, 250, 150, 51]),
        ((14, 169, 5350), "68_9_2_2", 47_760, [80, 154, 229, 256]),
        ((14, 9568, 3860), "34_63_2_2", 45_224, [143, 165, 188, 210]),
    ];
    for ((z, x, y), name, all, rows) in far {
        let sources = Sources::parse(&format!("pgdc_5m/{name}_5m_v2.0.tif")).unwrap();
        let inside = within(TileKey { z, x, y }, &sources.squares);
        let count = |posts: &[bool]| posts.iter().filter(|p| **p).count() as i32;
        assert!((count(&inside) - all).abs() <= 2, "{name}: {}", count(&inside));
        for (row, expected) in [0, 85, 170, 255].into_iter().zip(rows) {
            assert_eq!(count(&inside[row * N..][..N]), expected, "{name}, row {row}");
        }
    }
}

#[test]
fn a_header_is_read_whole_or_not_at_all() {
    let read = Sources::parse(
        "pgdc_5m/14_51_2_2_5m_v2.0.tif, pgdc_5m/14_51/14_51_2_1_5m_v2.0.tif, gmted/50N030W_mea075.tif",
    )
    .unwrap();
    assert_eq!(read.squares, [[1_050_000, -2_650_000], [1_050_000, -2_700_000]]);
    assert!(read.others && read.shared());
    let alone = Sources::parse("pgdc_5m/14_51_2_2_5m_v2.0.tif").unwrap();
    assert!(alone.any() && !alone.shared());
    let none = Sources::parse("srtm/N59E010.tif, etopo1/ETOPO1_Bed_g_geotiff.tif").unwrap();
    assert!(!none.any() && !none.shared());
    for damaged in [
        "",
        "pgdc_5m",
        "pgdc_5m/",
        "pgdc_5m/14_51_2_2.tif",
        "pgdc_5m/14_51_3_2_5m_v2.0.tif",
        "pgdc_5m/14_510_2_2_5m_v2.0.tif",
        "pgdc_5m/14_51_2_2_5m_v2.0.tif,",
        "pgdc_5m/14_51_2_2_5m_v2.0.tif, gmted",
    ] {
        assert!(Sources::parse(damaged).is_err(), "{damaged:?}");
    }
}

/// The two regions of the note: north of 59°, and of 50° from 150° E round to 130° W.
#[test]
fn only_fine_tiles_in_the_far_north_can_hold_any() {
    let at = |lat: f64, lon: f64, z| possible(TileKey::at(lat.to_radians(), lon.to_radians(), z).unwrap());
    for z in 10..=14 {
        for (lat, lon) in [(64.0, -22.6), (78.2, 15.5), (59.2, 10.0), (52.0, -174.0), (55.0, 160.0)] {
            assert!(at(lat, lon, z), "{lat} {lon} at zoom {z}");
        }
        for (lat, lon) in [(43.6, -110.7), (58.5, 10.0), (49.5, -175.0), (55.0, -120.0), (-75.0, 0.0)] {
            assert!(!at(lat, lon, z), "{lat} {lon} at zoom {z}");
        }
    }
    assert!((0..=9).all(|z| !at(64.0, -22.6, z)));
}

#[test]
fn the_logarithm_is_a_logarithm() {
    for x in [1e-6, 0.3, 0.999, 1.0, 1.41, 1.42, 7.0, 3.6e7] {
        assert!((ln(x) - x.ln()).abs() < 1e-11, "{x}: {} {}", ln(x), x.ln());
    }
}

/// Gate 2: a tile that's ArcticDEM's alone.
#[test]
fn gate_2_every_post_of_its_own_comes_down_by_the_geoid_there() {
    let geoid = egm96();
    for (z, x, y) in [(14, 7330, 4454), (12, 1442, 436), (10, 1011, 246), (14, 4917, 1844)] {
        let key = TileKey { z, x, y };
        let raw: Vec<f32> = (0..POSTS).map(|i| (i % 977) as f32 * 0.5).collect();
        let tile = fetched(key, &raw, ALONE).over_the_sea(&geoid, None, &[const { None }; 4]).unwrap();
        let n = f64::from(1_u32 << z);
        for (i, (h, raw)) in tile.heights().iter().zip(&raw).enumerate() {
            let along = |tile: u32, post: usize| (f64::from(tile) + (post as f64 + 0.5) / N as f64) / n;
            let lat = inverse_mercator_v(along(y, i / N));
            let expected = f64::from(*raw) - geoid.sample(lat, 2.0 * PI * along(x, i % N) - PI);
            assert!((f64::from(*h) - expected).abs() < 0.01, "{z}/{x}/{y} post {i}: {h} {expected}");
        }
    }
}

/// A tile as it might have come.
fn fetched(key: TileKey, heights: &[f32], header: &str) -> Fetched {
    let sources = Sources::parse(header).unwrap();
    Fetched { key, bytes: Vec::new(), heights: heights.to_vec(), sources }
}

const ALONE: &str = "pgdc_5m/14_54_1_1_5m_v2.0.tif";
const SHARED: &str = "pgdc_5m/29_20_2_1_5m_v2.0.tif, nrcan_cdem/cdem_dem_077A.tif";

/// Ground to survey, by how far east and south it is, zoom 14 posts.
type Ground = fn(f64, f64) -> f64;

const GROUNDS: [(&str, Ground); 3] = [
    ("plains", |x, y| 30.0 + 4.0 * (x / 90.0).sin() + 3.0 * (y / 70.0).sin()),
    ("hills", |x, y| {
        let small = 6.0 * (x / 15.0).sin() * (y / 17.0).sin();
        400.0 + 120.0 * (x / 150.0 + y / 210.0).sin() + 40.0 * (x / 70.0 - y / 90.0).sin() + small
    }),
    ("sea", |x, y| (12.0 * (x / 80.0 + y / 130.0).sin()).max(0.0)),
];

/// Metres of error, near −1 to 1, that a survey makes at a post: the same each time.
fn error(seed: u64, x: f64, y: f64) -> f64 {
    let mut bits = seed ^ (x as u64) << 32 ^ (y as u64);
    bits = (bits ^ bits >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ bits >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    (bits ^ bits >> 31) as f64 / u64::MAX as f64 * 2.0 - 1.0
}

/// A zoom 14 tile of two surveys of `ground`, ArcticDEM's where `its` says, by row and column.
fn surveyed(key: TileKey, ground: Ground, geoid: f64, its: impl Fn(usize, usize) -> bool) -> Vec<f32> {
    let heights = (0..POSTS).map(|i| {
        let (r, q) = (i / N, i % N);
        let (x, y) =
            (f64::from(key.x % 32) * N as f64 + q as f64, f64::from(key.y % 32) * N as f64 + r as f64);
        let height = if its(r, q) {
            ground(x, y) + geoid + 1.5 * (x / 300.0).sin() + 0.3 * error(1, x, y)
        } else {
            ground(x, y) + (y / 400.0).sin() + 0.1 * error(2, x, y)
        };
        ((height * 256.0).round() / 256.0) as f32
    });
    heights.collect()
}

/// The zoom 9 tile over `key`, of the same ground and `off` metres out.
fn over(key: TileKey, ground: Ground, off: f64) -> TerrainTile {
    let heights = (0..POSTS).map(|i| {
        let at = |k: usize, part: usize| (k * 32 + 4 + 8 * part) as f64;
        let sum: f64 = (0..16).map(|k| ground(at(i % N, k % 4), at(i / N, k / 4))).sum();
        (sum / 16.0 + off) as f32
    });
    let over = TileKey { z: PLAIN_ZOOM, x: key.x >> 5, y: key.y >> 5 };
    TerrainTile::from_heights(over, heights.collect()).unwrap()
}

/// A real tile of two surveys in the north of Canada, wholly in the square its header names.
const KEY: TileKey = TileKey { z: 14, x: 3422, y: 3867 };

/// Gate 3: a border that winds across the tile, a hole in ArcticDEM's side filled by the other
/// survey and an island of ArcticDEM's in the other's.
#[test]
fn gate_3_two_surveys_in_one_tile_are_told_apart() {
    let round = |r: usize, q: usize, at: (f64, f64), size: f64| {
        (r as f64 - at.0).powi(2) + (q as f64 - at.1).powi(2) < size * size
    };
    let its = |r: usize, q: usize| {
        let south = r as f64 > 128.0 + 40.0 * (q as f64 / 40.0).sin();
        if south { !round(r, q, (205.0, 70.0), 25.0) } else { round(r, q, (45.0, 180.0), 20.0) }
    };
    assert!(within(KEY, &Sources::parse(SHARED).unwrap().squares).iter().all(|inside| *inside));
    for (name, ground) in GROUNDS {
        for height in [-45.0, -12.0, 12.0, 65.0] {
            let geoid = level(height);
            let raw = surveyed(KEY, ground, height, its);
            let made = fetched(KEY, &raw, SHARED)
                .over_the_sea(&geoid, Some(&over(KEY, ground, 0.0)), &[const { None }; 4])
                .unwrap();
            let right = made.heights().iter().zip(&raw).enumerate().filter(|(i, (now, raw))| {
                let expected = if its(i / N, i % N) { f64::from(**raw) - height } else { f64::from(**raw) };
                (f64::from(**now) - expected).abs() < 0.01
            });
            let share = right.count() as f64 / POSTS as f64;
            println!("{name}, the geoid at {height}: {:.2}% right", share * 100.0);
            assert!(share >= 0.99, "{name}, the geoid at {height}: {share}");
        }
    }
}

/// Where the geoid is nearly at the sea's height, the tile is one survey's or the other's.
#[test]
fn a_faint_geoid_leaves_the_tile_whole() {
    let geoid = level(4.0);
    for arctic in [true, false] {
        let raw = surveyed(KEY, GROUNDS[0].1, 4.0, |_, _| arctic);
        let made = fetched(KEY, &raw, SHARED)
            .over_the_sea(&geoid, Some(&over(KEY, GROUNDS[0].1, 0.0)), &[const { None }; 4])
            .unwrap();
        let off = if arctic { 4.0 } else { 0.0 };
        assert!(made.heights().iter().zip(&raw).all(|(now, raw)| (raw - now - off).abs() < 0.01));
    }
}

/// A tile that zoom 9 misleads is put right by a neighbor that's certain, and both sides of the
/// edge then agree.
#[test]
fn a_certain_neighbor_settles_what_zoom_9_gets_wrong() {
    let (height, ground) = (30.0, GROUNDS[0].1);
    let geoid = level(height);
    let raw = surveyed(KEY, ground, height, |_, _| true);
    // Zoom 9 stands nearer the raised ground than the true one.
    let misled = over(KEY, ground, 26.0);
    let taken_off = |tile: &TerrainTile| f64::from(raw[0] - tile.heights()[0]);
    let alone = fetched(KEY, &raw, SHARED).over_the_sea(&geoid, Some(&misled), &[const { None }; 4]).unwrap();
    assert!(taken_off(&alone).abs() < 0.01, "{}", taken_off(&alone));
    for side in 0..4 {
        let (x, y) = [(1, 0), (-1, 0), (0, 1), (0, -1)][side];
        let key = TileKey { z: 14, x: KEY.x.wrapping_add_signed(x), y: KEY.y.wrapping_add_signed(y) };
        let theirs = fetched(key, &surveyed(key, ground, height, |_, _| true), ALONE);
        let mut beside = [const { None }; 4];
        beside[side] = Some(Arc::new(theirs.answer(&geoid, None).unwrap()));
        let settled = fetched(KEY, &raw, SHARED).over_the_sea(&geoid, Some(&misled), &beside).unwrap();
        assert!((taken_off(&settled) - height).abs() < 0.01, "side {side}: {}", taken_off(&settled));
    }
}

/// Where the only other source is the sea bed, rough ground is ArcticDEM's whatever zoom 9 says, and
/// the bed's stays as it was. Another survey's ground can be rough too, so beside one zoom 9 is heard.
#[test]
fn rough_ground_beside_the_sea_bed_is_arcticdems() {
    let (height, geoid) = (27.0, level(27.0));
    let land = |r: usize, q: usize| r as f64 > 150.0 + 20.0 * (q as f64 / 50.0).sin();
    let mut heights = surveyed(KEY, GROUNDS[0].1, height, |_, _| true);
    for (i, h) in heights.iter_mut().enumerate().filter(|(i, _)| !land(i / N, i % N)) {
        let at = |tile: u32, post: usize| f64::from(tile % 32) * N as f64 + post as f64;
        *h = (GROUNDS[0].1(at(KEY.x, i % N), at(KEY.y, i / N)) + height / 2.0) as f32;
    }
    // The bed is as far below the raised land as above the true, so the step between them says
    // nothing, and zoom 9 is as high as the raised.
    let misled = over(KEY, GROUNDS[0].1, height);
    let right = |other: &str| {
        let from = format!("pgdc_5m/29_20_2_1_5m_v2.0.tif, {other}");
        let made =
            fetched(KEY, &heights, &from).over_the_sea(&geoid, Some(&misled), &[const { None }; 4]).unwrap();
        let mut share = [0.0; 2];
        for (i, (now, raw)) in made.heights().iter().zip(&heights).enumerate() {
            let its = land(i / N, i % N);
            let expected = f64::from(*raw) - if its { height } else { 0.0 };
            share[usize::from(its)] += f64::from(u8::from((f64::from(*now) - expected).abs() < 0.01));
        }
        let of = heights.iter().enumerate().filter(|(i, _)| land(i / N, i % N)).count() as f64;
        [share[0] / (POSTS as f64 - of), share[1] / of]
    };
    let [bed, land] = right("etopo1/ETOPO1_Bed_g_geotiff.tif");
    assert!(bed > 0.99 && land > 0.99, "{bed} of the bed and {land} of the land");
    let [_, land] = right("gmted/70N120W_20101117_gmted_mea075.tif");
    assert!(land < 0.01, "{land}: nothing misleads here, so this shows nothing");
}

/// A neighbor that takes another survey's ground for ArcticDEM's, along with its own, can be put
/// right in that part alone: it doesn't drag this tile's ground with it. That's so where a step
/// parts the two, and where they run into each other for a stretch, as at Bíldudalur.
#[test]
fn a_neighbor_s_mistake_in_one_part_stays_there() {
    // Where the two meet, a row that doesn't end a piece.
    const BORDER: usize = PIECE * 8 - 5;
    let (height, ground) = (60.0, GROUNDS[0].1);
    let geoid = level(height);
    let west = TileKey { x: KEY.x - 1, ..KEY };
    for joined in [0, 24] {
        // ArcticDEM's in the north. The other survey's is 30 m too high in the south, so the step
        // between them is as high whether the geoid comes off the north or not. In the neighbor's
        // first `joined` posts there's no step: the one slopes down to the other.
        let north = |r: usize| r < BORDER;
        let raw = |key: TileKey| -> Vec<f32> {
            let true_ground = surveyed(key, ground, height, |_, _| false).into_iter().enumerate();
            let off = |r: usize, q: usize| match key == west && q < joined {
                true => 60.0 - 30.0 * ((r as f32 - 32.0) / 192.0).clamp(0.0, 1.0),
                false if north(r) => 60.0,
                false => 30.0,
            };
            true_ground.map(|(i, h)| h + off(i / N, i % N)).collect()
        };
        // What share of the north's posts, and of the south's, came down.
        let taken = |tile: &TerrainTile, key: TileKey| {
            let raw = raw(key);
            let came_down = |rows: std::ops::Range<usize>| {
                let posts = rows.start * N..rows.end * N;
                let of = posts.len() as f64;
                posts.filter(|&i| raw[i] - tile.heights()[i] > 1.0).count() as f64 / of
            };
            [came_down(0..BORDER), came_down(BORDER..N)]
        };
        // Zoom 9 has the true ground over the neighbor, and the south's as it is here.
        let (theirs, mine) = (over(west, ground, 0.0), over(KEY, ground, 30.0));
        let fetched = |key: TileKey| fetched(key, &raw(key), SHARED);
        let alone = fetched(west).over_the_sea(&geoid, Some(&theirs), &[const { None }; 4]).unwrap();
        assert!(taken(&alone, west)[1] > 0.99, "the neighbor makes no mistake");
        let mut beside = [const { None }; 4];
        let answer = fetched(west).answer(&geoid, Some(&theirs)).unwrap();
        let (_, regions) = &answer.sides[0];
        assert_ne!(regions[BORDER - 1], regions[BORDER], "a region ends at the step");
        beside[1] = Some(Arc::new(answer));
        let settled = fetched(KEY).over_the_sea(&geoid, Some(&mine), &beside).unwrap();
        let share = taken(&settled, KEY);
        assert!(share[0] > 0.99 && share[1] < 0.01, "joined by {joined}: {share:?} of the north and south");
    }
}
