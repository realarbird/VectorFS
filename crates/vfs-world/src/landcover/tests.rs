use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A WorldCover-like map: a little-endian TIFF of `width` by `height` classes from `class(x, y)`,
/// tiled in `block` squares, each zlib-compressed, its north-west corner at `(west, north)`
/// degrees and `pixel` degrees a pixel.
fn cog_file(
    width: u32,
    height: u32,
    block: u32,
    west: f64,
    north: f64,
    pixel: f64,
    class: impl Fn(u32, u32) -> u8,
) -> Vec<u8> {
    let (across, down) = (width.div_ceil(block), height.div_ceil(block));
    let blocks: Vec<Vec<u8>> = (0..down)
        .flat_map(|by| (0..across).map(move |bx| (bx, by)))
        .map(|(bx, by)| {
            let raw: Vec<u8> = (0..block * block)
                .map(|i| {
                    let (x, y) = (bx * block + i % block, by * block + i / block);
                    if x < width && y < height { class(x, y) } else { 0 }
                })
                .collect();
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(&raw).unwrap();
            z.finish().unwrap()
        })
        .collect();
    let n = blocks.len() as u32;
    // Entries: tag, type, count, inline value or offset of the values placed after the IFD.
    let entries = 12_u32;
    let ifd_end = 8 + 2 + entries * 12 + 4;
    let (offsets_at, lengths_at) = (ifd_end, ifd_end + 4 * n);
    let (scale_at, tie_at) = (lengths_at + 4 * n, lengths_at + 4 * n + 24);
    let data_at = tie_at + 48;
    let mut file = b"II*\0".to_vec();
    file.extend(8_u32.to_le_bytes());
    file.extend((entries as u16).to_le_bytes());
    let mut entry = |tag: u16, kind: u16, count: u32, value: u32| {
        file.extend(tag.to_le_bytes());
        file.extend(kind.to_le_bytes());
        file.extend(count.to_le_bytes());
        file.extend(value.to_le_bytes());
    };
    entry(256, 4, 1, width);
    entry(257, 4, 1, height);
    entry(258, 3, 1, 8);
    entry(259, 3, 1, 8);
    entry(262, 3, 1, 3);
    entry(277, 3, 1, 1);
    entry(322, 3, 1, block);
    entry(323, 3, 1, block);
    entry(324, 4, n, offsets_at);
    entry(325, 4, n, lengths_at);
    entry(33550, 12, 3, scale_at);
    entry(33922, 12, 6, tie_at);
    file.extend(0_u32.to_le_bytes());
    let mut at = data_at;
    for b in &blocks {
        file.extend(at.to_le_bytes());
        at += b.len() as u32;
    }
    for b in &blocks {
        file.extend((b.len() as u32).to_le_bytes());
    }
    for v in [pixel, pixel, 0.0, 0.0, 0.0, 0.0, west, north, 0.0] {
        file.extend(v.to_le_bytes());
    }
    assert_eq!(file.len() as u32, data_at);
    for b in blocks {
        file.extend(b);
    }
    file
}

/// Squares held in memory, counting the blocks read and forgotten.
struct Memory {
    files: HashMap<Square, Vec<u8>>,
    reads: AtomicUsize,
    forgotten: AtomicUsize,
}
impl Memory {
    fn new(files: HashMap<Square, Vec<u8>>) -> Self {
        Self { files, reads: AtomicUsize::new(0), forgotten: AtomicUsize::new(0) }
    }
}

impl Blocks for Memory {
    fn cog(&self, square: Square) -> Result<Option<Arc<Cog>>, WorldError> {
        let Some(file) = self.files.get(&square) else { return Ok(None) };
        match Cog::parse(file)? {
            Header::Cog(cog) => Ok(Some(Arc::new(cog))),
            Header::Short(_) => panic!("whole file is short"),
        }
    }
    fn block(&self, square: Square, cog: &Cog, block: usize) -> Result<Vec<u8>, WorldError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let (start, length) = (cog.offsets[block] as usize, cog.lengths[block] as usize);
        Ok(self.files[&square][start..start + length].to_vec())
    }
    fn forget(&self, _square: Square, _block: usize) {
        self.forgotten.fetch_add(1, Ordering::Relaxed);
    }
}

/// A 3-degree square at 0.01 degrees a pixel, in 64-pixel blocks, classes by place.
const PIXEL: f64 = 0.01;
fn pattern(x: u32, y: u32) -> u8 {
    [class::TREE, class::GRASS, class::BARE, class::WATER, class::BUILT][((x + 2 * y) % 5) as usize]
}
fn square_file(square: Square, class: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    cog_file(300, 300, 64, f64::from(square.west), f64::from(square.south + 3), PIXEL, class)
}
fn kjac() -> TileKey {
    TileKey::at(43.6073_f64.to_radians(), (-110.7377_f64).to_radians(), CLASS_ZOOM).unwrap()
}
/// A pixel's centre, degrees.
fn centre(key: TileKey, column: usize, row: usize) -> (f64, f64) {
    let n = f64::from(1_u32 << key.z);
    let v = (f64::from(key.y) + (row as f64 + 0.5) / CLASS_SIZE as f64) / n;
    let u = (f64::from(key.x) + (column as f64 + 0.5) / CLASS_SIZE as f64) / n;
    (inverse_mercator_v(v).to_degrees(), u * 360.0 - 180.0)
}

#[test]
fn squares_are_named_by_their_south_west_corner() {
    assert_eq!(Square::at(43.6, -110.7), Square { south: 42, west: -111 });
    assert_eq!(Square::at(43.6, -110.7).name(), "N42W111");
    assert_eq!(Square::at(42.36, -71.0).name(), "N42W072");
    assert_eq!(Square::at(-33.9, 151.2).name(), "S36E150");
    assert_eq!(Square::at(0.5, -0.5).name(), "N00W003");
}

#[test]
fn a_header_gives_the_layout_or_asks_for_more() {
    let square = Square { south: 42, west: -111 };
    let file = square_file(square, pattern);
    let Header::Cog(cog) = Cog::parse(&file).unwrap() else { panic!("short") };
    assert_eq!((cog.width, cog.height, cog.block_width, cog.block_height), (300, 300, 64, 64));
    assert_eq!((cog.offsets.len(), cog.west, cog.north, cog.pixel), (25, -111.0, 45.0, (PIXEL, PIXEL)));
    // Cut short, it says how much it needs, and that is enough.
    let Header::Short(needed) = Cog::parse(&file[..40]).unwrap() else { panic!("not short") };
    assert!(needed > 40);
    let mut have = 40;
    let mut needed = needed;
    while let Header::Short(n) = Cog::parse(&file[..needed]).unwrap() {
        assert!(n > have, "asks for more each time");
        have = needed;
        needed = n;
    }
    // Not WorldCover's format: refused.
    let mut big_endian = file.clone();
    big_endian[..4].copy_from_slice(b"MM\0*");
    assert!(Cog::parse(&big_endian).is_err());
    let mut uncompressed = file.clone();
    // The compression entry is the fourth: tag 259, type 3, count 1, value 8.
    let entry = 8 + 2 + 3 * 12;
    assert_eq!(&uncompressed[entry..entry + 2], &259_u16.to_le_bytes());
    uncompressed[entry + 8] = 1;
    assert!(Cog::parse(&uncompressed).is_err());
}

/// A header claiming an image too big to be a map is refused, not multiplied out.
#[test]
fn an_impossibly_large_image_is_refused() {
    let mut file = square_file(Square { south: 42, west: -111 }, pattern);
    // Width is the first entry and the block width the seventh: four billion pixels in blocks of one.
    file[8 + 2 + 8..8 + 2 + 12].copy_from_slice(&u32::MAX.to_le_bytes());
    let entry = 8 + 2 + 6 * 12;
    assert_eq!(&file[entry..entry + 2], &322_u16.to_le_bytes());
    file[entry + 8..entry + 10].copy_from_slice(&1_u16.to_le_bytes());
    assert!(Cog::parse(&file).is_err());
}

#[test]
fn a_tile_takes_each_pixel_s_class_at_its_centre() {
    let square = Square { south: 42, west: -111 };
    let source = Memory::new(HashMap::from([(square, square_file(square, pattern))]));
    let tile = build_tile(kjac(), &source).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for row in 0..CLASS_SIZE {
        for column in 0..CLASS_SIZE {
            let (lat, lon) = centre(kjac(), column, row);
            let (x, y) = (((lon + 111.0) / PIXEL).floor() as u32, ((45.0 - lat) / PIXEL).floor() as u32);
            assert_eq!(tile.at(column, row), pattern(x, y), "{column},{row}");
            seen.insert(tile.at(column, row));
        }
    }
    assert_eq!(seen.len(), 5);
    // The tile lies within one 64-pixel block, read once though every pixel uses it.
    assert_eq!(source.reads.load(Ordering::Relaxed), 1);
}

#[test]
fn a_tile_across_squares_reads_each_and_leaves_the_sea_without_data() {
    // The meridian 111 W crosses tile x 1570 at zoom 13.
    let key = TileKey { z: CLASS_ZOOM, x: 1570, y: kjac().y };
    let west = Square { south: 42, west: -114 };
    let east = Square { south: 42, west: -111 };
    let source = Memory::new(HashMap::from([
        (west, square_file(west, |_, _| class::TREE)),
        (east, square_file(east, |_, _| class::SNOW)),
    ]));
    let tile = build_tile(key, &source).unwrap();
    for column in 0..CLASS_SIZE {
        let (_, lon) = centre(key, column, 0);
        let expected = if lon < -111.0 { class::TREE } else { class::SNOW };
        assert!((0..CLASS_SIZE).all(|row| tile.at(column, row) == expected), "column {column}");
    }
    assert!(tile.classes.contains(&class::TREE) && tile.classes.contains(&class::SNOW));
    // With no map for the east square, its side has no data.
    let source = Memory::new(HashMap::from([(west, square_file(west, |_, _| class::TREE))]));
    let tile = build_tile(key, &source).unwrap();
    assert!(tile.classes.contains(&class::TREE) && tile.classes.contains(&class::NO_DATA));
    assert!(build_tile(TileKey { z: 12, x: 785, y: 1500 }, &source).is_err(), "only zoom 13");
}

#[test]
fn a_damaged_block_is_an_error_not_a_tile() {
    let square = Square { south: 42, west: -111 };
    let mut file = square_file(square, pattern);
    let Header::Cog(cog) = Cog::parse(&file).unwrap() else { panic!() };
    let Some((block, _)) = cog.locate(43.6073, -110.7377) else { panic!() };
    let start = cog.offsets[block] as usize;
    file[start + 2] ^= 0xff;
    file[start + 3] ^= 0xff;
    let source = Memory::new(HashMap::from([(square, file)]));
    assert!(build_tile(kjac(), &source).is_err());
    // It is dropped from wherever it was kept, so the next try fetches it again.
    assert_eq!(source.forgotten.load(Ordering::Relaxed), 1);
}

/// Georeferencing that isn't finite, an integer field given as a float, and a field pointing far
/// past the bytes are refused or asked about, never panicked on or read as a map.
#[test]
fn a_header_s_numbers_are_checked() {
    let square = Square { south: 42, west: -111 };
    for pixel in [f64::INFINITY, f64::NAN] {
        let file = cog_file(300, 300, 64, -111.0, 45.0, pixel, pattern);
        assert!(Cog::parse(&file).is_err(), "pixel {pixel}");
    }
    let file = cog_file(300, 300, 64, f64::NAN, 45.0, PIXEL, pattern);
    assert!(Cog::parse(&file).is_err(), "west NaN");
    // The width (first entry) as a FLOAT, type 11, still four bytes inline.
    let mut float_width = square_file(square, pattern);
    float_width[8 + 2 + 2..8 + 2 + 4].copy_from_slice(&11_u16.to_le_bytes());
    assert!(Cog::parse(&float_width).is_err());
    // The block offsets (ninth entry) said to lie at the end of the address space.
    let mut far = square_file(square, pattern);
    let entry = 8 + 2 + 8 * 12;
    assert_eq!(&far[entry..entry + 2], &324_u16.to_le_bytes());
    far[entry + 8..entry + 12].copy_from_slice(&u32::MAX.to_le_bytes());
    match Cog::parse(&far) {
        Ok(Header::Short(needed)) => assert!(needed > MAX_HEADER_BYTES),
        other => panic!("{other:?}"),
    }
}

/// The real map at Jackson Hole: the airport built up in a valley of grass (sagebrush). Needs the
/// network; run by hand.
#[test]
#[ignore = "needs the network"]
fn jackson_hole_is_grass_with_its_airport_built_up() {
    let cache = std::env::temp_dir().join(format!("vfs-landcover-kjac-{}", std::process::id()));
    let tile = build_tile(kjac(), &WorldCover::new(Some(cache.clone()))).unwrap();
    let count = |c: u8| tile.classes.iter().filter(|&&x| x == c).count();
    assert!(count(class::GRASS) > tile.classes.len() / 2, "grass {}", count(class::GRASS));
    assert!(count(class::BUILT) > 0 && count(class::TREE) > 0);
    assert_eq!(count(class::NO_DATA), 0);
    // Kept on disk, header and blocks, with no temporary files left; a fresh reader builds the
    // same tile from them.
    let square = cache.join("worldcover/v200/N42W111");
    assert!(square.join("header").exists());
    let leftovers = std::fs::read_dir(square.join("blocks"))
        .unwrap()
        .chain(std::fs::read_dir(&square).unwrap())
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".partial"))
        .count();
    assert_eq!(leftovers, 0);
    let again = build_tile(kjac(), &WorldCover::new(Some(cache.clone()))).unwrap();
    assert_eq!(again.classes, tile.classes);
    std::fs::remove_dir_all(cache).unwrap();
}

/// Open sea, where WorldCover has no map: a tile of no data, the square remembered as absent so
/// it is not asked for again. Needs the network; run by hand.
#[test]
#[ignore = "needs the network"]
fn the_open_sea_has_no_map() {
    let cache = std::env::temp_dir().join(format!("vfs-landcover-{}", std::process::id()));
    let source = WorldCover::new(Some(cache.clone()));
    let key = TileKey::at(40.0_f64.to_radians(), (-60.0_f64).to_radians(), CLASS_ZOOM).unwrap();
    let tile = build_tile(key, &source).unwrap();
    assert!(tile.classes.iter().all(|&c| c == class::NO_DATA));
    assert!(cache.join("worldcover/v200/N39W060/absent").exists());
    std::fs::remove_dir_all(cache).unwrap();
}

/// Sets a cached file's modified time to `seconds` after the epoch, so the oldest is known.
fn written_at(path: &std::path::Path, seconds: u64) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_times(
            std::fs::FileTimes::new()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
        )
        .unwrap();
}

/// m8-cache-bounds.md gate 1: each block kept counts against the cache's budget, and the sweep
/// holds the folder to it, the oldest written first and a partial file never.
#[test]
fn the_cache_is_held_to_its_budget() {
    let root = std::env::temp_dir().join(format!("vfs-landcover-budget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = WorldCover::with_limit(Some(root.clone()), 100);
    let square = Square { south: 42, west: -111 };
    let folder = root.join(CACHE_DIR).join(square.name());
    source.keep(square, "blocks/1", &[1; 40]);
    source.keep(square, "blocks/2", &[2; 40]);
    written_at(&folder.join("blocks/1"), 1);
    written_at(&folder.join("blocks/2"), 2);
    // A write in flight: counted, never removed.
    std::fs::write(folder.join("blocks/3.partial"), [3; 10]).unwrap();
    // 130 bytes, over the 100.
    source.keep(square, "blocks/4", &[4; 40]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while folder.join("blocks/1").exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(!folder.join("blocks/1").exists(), "the oldest block is removed");
    for kept in ["blocks/2", "blocks/3.partial", "blocks/4"] {
        assert!(folder.join(kept).exists(), "{kept} is kept");
    }
    std::fs::remove_dir_all(&root).unwrap();
}
