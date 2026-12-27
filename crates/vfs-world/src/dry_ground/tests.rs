use super::*;
use crate::airports::{Airport, find_airport, metres_per_radian};
use crate::geoid::Geoid;
use crate::surface::SurfaceSnapshot;
use crate::tiles::TerrainTile;
use vfs_core::types::{TerrainSampler, TerrainSurface};

/// A cover of a few classes in blocks, written out by hand: its four quarters are four contact tiles. Blocks are
/// of 32 cells, so a tile is four by four.
const BLOCKS: [&str; 8] = [
    "wwwwgggg", //
    "wwggggbb", //
    "wg..gmmb", //
    "gggwgmww", //
    "ttttwwww", //
    "tcscnwwn", //
    "tccsgggg", //
    "wwwwllgg", //
];
/// The north-west, north-east, south-west and south-east contact tiles that makes, `#` dry.
const DRY: [[&str; 4]; 4] = [
    ["....", "..##", ".#..", "###."],
    ["####", "####", "####", "##.."],
    ["####", "####", "####", "...."],
    ["....", "....", "####", "####"],
];

fn class_of(letter: u8) -> u8 {
    match letter {
        b'w' => class::WATER,
        b'.' | b'n' => class::NO_DATA,
        b'g' => class::GRASS,
        b'b' => class::BUILT,
        b'm' => class::WETLAND,
        b't' => class::TREE,
        b'c' => class::CROP,
        b's' => class::BARE,
        b'l' => class::SNOW,
        _ => unreachable!(),
    }
}

/// The cover's tiles of those `keys`, by the letter of each cell of the whole map, columns and rows from its
/// north-west corner.
fn covers(keys: &[(u32, u32)], letter: impl Fn([usize; 2]) -> u8) -> HashMap<TileKey, LandCoverTile> {
    let tile = |&(x, y): &(u32, u32)| {
        let [west, north] = [x, y].map(|v| v as usize * CLASS_SIZE);
        let cells = (0..CLASS_SIZE * CLASS_SIZE).map(|i| [west + i % CLASS_SIZE, north + i / CLASS_SIZE]);
        let key = TileKey { z: CLASS_ZOOM, x, y };
        (key, LandCoverTile { key, classes: cells.map(|cell| class_of(letter(cell))).collect() })
    };
    keys.iter().map(tile).collect()
}

/// A cover's tile and the eight round it.
fn round(x: u32, y: u32) -> Vec<(u32, u32)> {
    (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))).collect()
}

/// Gate 3's cover by hand: inside every block each cell of its four tiles is as written beside it.
#[test]
fn a_made_up_cover_comes_out_block_for_block() {
    let covers = covers(&round(4_210, 2_700), |[column, row]| {
        let block = [column, row].map(|v| v % CLASS_SIZE / 32);
        BLOCKS[block[1]].as_bytes()[block[0]]
    });
    for (i, dry) in DRY.iter().enumerate() {
        let key = TileKey { z: CONTACT_ZOOM, x: 8_420 + i as u32 % 2, y: 5_400 + i as u32 / 2 };
        let tile = DryTile::from_cover(key, &covers).unwrap();
        let inside = |cell: &usize| (1..31).contains(&(cell % 32));
        for row in (0..CELLS).filter(inside) {
            for column in (0..CELLS).filter(inside) {
                let want = dry[row / 32].as_bytes()[column / 32] == b'#';
                assert_eq!(tile.dry(column, row), want, "tile {i}, column {column}, row {row}");
            }
        }
    }
    let elsewhere = TileKey { z: CONTACT_ZOOM, x: 8_424, y: 5_400 };
    assert_eq!(DryTile::from_cover(elsewhere, &covers), None, "a tile of another cover");
    let wrong = TileKey { z: CONTACT_ZOOM + 1, x: 8_420, y: 5_400 };
    assert_eq!(DryTile::from_cover(wrong, &covers), None, "another zoom's");
}

/// Water and no data cell by cell, and what's dry beside it. Four tiles meet in the middle: after the eighth
/// column and the fifth row.
const DRAWN: [[&str; 2]; 10] = [
    ["gggggggggggggggg", "...##########..."],
    ["gwggggggggggggng", "...##########..."],
    ["gggggggggggggggg", "...########....."],
    ["ggggggggggggwggg", "######...##...##"],
    ["gggggggwgggggggg", "######....#...##"],
    ["ggggggggwggggggg", "######....######"],
    ["gggggggggggggggg", "..#####...######"],
    ["wggggggggggggggg", "..#########....#"],
    ["wgggggggggggwwgg", "..#########....."],
    ["ggggggggggggggww", "..#########....."],
];

/// Gate 3's cover by hand, the margin: across the edges of contact tiles in one of the cover's, and of the
/// cover's own.
#[test]
fn a_cell_beside_water_isn_t_dry_across_the_tiles_edges_too() {
    for corner in [[4_210 * 256 + 128, 2_700 * 256 + 128], [4_211 * 256, 2_701 * 256]] {
        let start = [corner[0] - 8, corner[1] - 5];
        let covers = covers(&round(4_210, 2_700), |[column, row]| {
            let line = DRAWN.get(row.wrapping_sub(start[1]));
            *line.and_then(|line| line[0].as_bytes().get(column.wrapping_sub(start[0]))).unwrap_or(&b'g')
        });
        for (row, [_, want]) in DRAWN.iter().enumerate() {
            let is = |column: usize| {
                let at = [start[0] + column, start[1] + row];
                let key = TileKey { z: CONTACT_ZOOM, x: (at[0] / CELLS) as u32, y: (at[1] / CELLS) as u32 };
                DryTile::from_cover(key, &covers).unwrap().dry(at[0] % CELLS, at[1] % CELLS)
            };
            let is: String = (0..16).map(|column| if is(column) { '#' } else { '.' }).collect();
            // What's drawn has only grass round it.
            assert_eq!(is, *want, "row {row} at {corner:?}");
        }
    }
}

/// The map's west edge is beside its east one, and past its north edge there's nothing.
#[test]
fn the_margin_goes_round_the_map() {
    let last = (1 << CLASS_ZOOM) - 1;
    let east = last as usize * CLASS_SIZE + CLASS_SIZE - 1;
    let covers = covers(&[(0, 0), (last, 0)], |at| if at == [east, 9] { b'w' } else { b'g' });
    let tile = DryTile::from_cover(TileKey { z: CONTACT_ZOOM, x: 0, y: 0 }, &covers).unwrap();
    assert_eq!(tile.count(), CELLS * CELLS - 3);
    assert!((8..=10).all(|row| !tile.dry(0, row)));
}

/// Tiles with something in each corner, all dry, none dry, and noise.
fn some() -> Vec<(TileKey, DryTile)> {
    let corners = DryTile::of(|x, y| (x, y) == (0, 0) || (x, y) == (127, 0) || (x, y) == (3, 127));
    let noise = DryTile::of(|x, y| (x * 7_919 + y * 104_729) % 13 < 5);
    let tiles = [corners, DryTile::of(|_, _| true), DryTile::of(|_, _| false), noise];
    let keys = [(0, 16_383), (5, 7), (5, 8), (16_383, 0)];
    keys.map(|(x, y)| TileKey { z: CONTACT_ZOOM, x, y }).into_iter().zip(tiles).collect()
}

#[test]
fn a_file_gives_back_its_tiles_and_a_damaged_one_none() {
    let tiles = some();
    let file = DryGround::encode(&tiles);
    let map = DryGround::decode(&file).unwrap();
    assert_eq!(map.len(), 4);
    for (key, tile) in &tiles {
        assert_eq!(map.tile(*key).unwrap().unwrap(), *tile, "{}", key.name());
    }
    for (z, x, y) in [(14, 5, 6), (14, 6, 7), (13, 5, 7), (15, 5, 7), (17, 65_541, 7)] {
        assert!(map.tile(TileKey { z, x, y }).is_none(), "{z}/{x}/{y}");
    }
    for cut in 0..file.len() {
        assert!(DryGround::decode(&file[..cut]).is_err(), "cut to {cut} bytes");
    }
    let mut swapped = file.clone();
    swapped[12..24].rotate_left(6);
    assert!(DryGround::decode(&swapped).is_err(), "out of order");
    // Lengths moved from one tile to the next: read, and refused where they're unpacked.
    let mut moved = file.clone();
    (moved[16], moved[22]) = (moved[16] - 1, moved[22] + 1);
    let map = DryGround::decode(&moved).unwrap();
    assert!(map.tile(tiles[0].0).unwrap().is_err() && map.tile(tiles[1].0).unwrap().is_err());
}

/// Every tile of the app's own file unpacks and has something dry, so `beside` can't fail.
#[test]
fn the_app_s_file_is_whole() {
    let map = dry_ground();
    assert!(map.len() > 5_000, "{} tiles", map.len());
    for key in map.keys() {
        let tile = map.tile(key).unwrap().unwrap();
        assert!(tile.count() >= 50, "{}", key.name());
    }
}

/// The constant is the manifest's, and so is the file's length.
#[test]
fn the_app_s_file_is_the_one_its_manifest_names() {
    let manifest = include_str!("../../data/dry-ground/manifest.json");
    let manifest: serde_json::Value = serde_json::from_str(manifest).unwrap();
    let named = &manifest["dry-ground.bin"];
    assert_eq!((named["sha256"].as_str(), named["bytes"].as_u64()), (Some(SHA256), Some(FILE.len() as u64)));
    assert!(whole(FILE).is_ok());
}

/// One bit of a tile east of Amsterdam flipped: of those that still unpack, the one that gives the most dry
/// cells where there were none. Nothing but the hash sees it.
#[test]
fn a_damaged_file_is_refused_before_any_of_its_tiles_is_asked_for() {
    let map = dry_ground();
    let key = TileKey { z: CONTACT_ZOOM, x: 8_512, y: 5_322 };
    let at = map.keys().position(|k| k == key).unwrap();
    let was = map.tile(key).unwrap().unwrap();
    let ends = [map.tiles[at - 1].1, map.tiles[at].1].map(|end| end + FILE.len() - map.packed.len());
    let mut file = FILE.to_vec();
    let mut worst = (0, 0);
    let (mut refused, mut read) = (0, 0);
    for bit in ends[0] * 8..ends[1] * 8 {
        file[bit / 8] ^= 1 << (bit % 8);
        match DryTile::unpack(&file[ends[0]..ends[1]]) {
            Ok(tile) => {
                let cells = (0..CELLS * CELLS).map(|i| (i % CELLS, i / CELLS));
                let turned = cells.filter(|(x, y)| tile.dry(*x, *y) && !was.dry(*x, *y)).count();
                worst = worst.max((turned, bit));
                read += 1;
            }
            Err(_) => refused += 1,
        }
        file[bit / 8] ^= 1 << (bit % 8);
    }
    let (turned, bit) = worst;
    println!("{read} flips are read and {refused} aren't; bit {bit} turns {turned} cells dry");
    assert!(turned > 5_000 && file == FILE);
    file[bit / 8] ^= 1 << (bit % 8);
    // It's read, and that tile's ground is another.
    assert!(DryGround::decode(&file).unwrap().tile(key).unwrap().unwrap() != was);
    assert!(matches!(whole(&file), Err(WorldError::Database(_))));
    assert!(whole(&FILE[..FILE.len() - 1]).is_err());
}

fn surface(airport: &str, height: f32, round: TileKey) -> (Airport, SurfaceSnapshot) {
    let geoid = Geoid::parse_pgm(include_bytes!("../../../../public/assets/geoid-egm96-15.pgm")).unwrap();
    let airport = find_airport(airport).unwrap();
    let mut surface = SurfaceSnapshot::new(Arc::new(geoid));
    for key in round.neighbours().chain([round]) {
        let tile = TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap();
        surface.insert_tile(Arc::new(tile)).unwrap();
    }
    surface.set_airport(&airport).unwrap();
    (airport, surface)
}

/// Past the grass strip of Amsterdam's runways the map decides at and below 0 m, and nothing over it. The
/// ground's level here, so only the map tells one place from the next.
#[test]
fn the_map_decides_only_at_and_below_the_sea_s_level() {
    let r = &find_airport("EHAM").unwrap().runways[0];
    let [north, east] = metres_per_radian(r.lat);
    let middle = [(r.lat + r.end_lat) / 2.0, (r.lon + r.end_lon) / 2.0];
    let round = TileKey::at(middle[0], middle[1], CONTACT_ZOOM).unwrap();
    let mut told = [0; 2];
    for height in [-3.0, 0.0, 0.001, 3.0] {
        let (airport, surface) = surface("EHAM", height, round);
        for (dn, de) in (-15..=15).flat_map(|n| (-15..=15).map(move |e| (f64::from(n), f64::from(e)))) {
            let [lat, lon] = [middle[0] + dn * 100.0 / north, middle[1] + de * 100.0 / east];
            let (key, [column, row]) = cell_at(lat, lon);
            let near = airport.runways.iter().any(|r| {
                let along = [(r.end_lat - r.lat) * north, (r.end_lon - r.lon) * east];
                let at = [(lat - r.lat) * north, (lon - r.lon) * east];
                let whole = along[0].hypot(along[1]);
                let across = (at[0] * along[1] - at[1] * along[0]).abs() / whole;
                let on = (at[0] * along[0] + at[1] * along[1]) / whole;
                across < 400.0 && on > -400.0 && on < whole + 400.0
            });
            if near {
                continue;
            }
            let dry = dry_ground().tile(key).is_some_and(|tile| tile.unwrap().dry(column, row));
            let want = if height > 0.0 || dry { TerrainSurface::Grass } else { TerrainSurface::Water };
            let sample = surface.sample(lat, lon);
            assert_eq!(sample.surface, want, "{height} m, {dn} {de}");
            assert_eq!(sample.friction, if want == TerrainSurface::Water { 0.08 } else { 0.42 });
            told[usize::from(dry)] += 1;
        }
    }
    assert!(told.iter().all(|n| *n > 50), "both kinds of ground are there: {told:?}");
}

/// Off the map a surface's identity is what it was before there was one, so recordings made there still replay.
/// These are the level ground's, computed by the commit before the map's.
#[test]
fn off_the_map_an_identity_is_as_it_was() {
    let frozen = [
        ("KJAC", "eb529e29a4eff0d30b037bd96fa93a167c715a82ef6329cfb4e2529bb74944bc"),
        ("1AA1", "cc002c1ede4871c6bd62bb4cf6e613aad44b23204f9c0aac9b2ffea7d2258771"),
        ("KDEN", "5296d1b75d8d6035a94e8220439585964b8e130f25fd6c528623a8ca4998baab"),
    ];
    for (icao, identity) in frozen {
        let r = &find_airport(icao).unwrap().runways[0];
        let (lat, lon) = ((r.lat + r.end_lat) / 2.0, (r.lon + r.end_lon) / 2.0);
        let round = TileKey::at(lat, lon, CONTACT_ZOOM).unwrap();
        let on_the_map = |key: TileKey| dry_ground().tile(key).is_some();
        assert!(!round.neighbours().chain([round]).any(on_the_map), "{icao}");
        let (_, surface) = surface(icao, -3.0, round);
        assert_eq!(surface.replay_identity(lat, lon).unwrap(), identity, "{icao}");
    }
}
