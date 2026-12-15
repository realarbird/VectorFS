use super::*;
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;

/// A map in NSIDC's layout whose first `rows` rows have each cell from `code(column, row)`, cut
/// off after them (a window reads only as far as its last row).
fn synthetic(rows: usize, code: impl Fn(usize, usize) -> u8) -> SnowMap {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    let mut header = *b"II*\0\0\0\0\0";
    header[4..].copy_from_slice(&((8 + GRID * GRID) as u32).to_le_bytes());
    gz.write_all(&header).unwrap();
    let mut line = vec![0u8; GRID];
    for row in 0..rows {
        for (column, cell) in line.iter_mut().enumerate() {
            *cell = code(column, row);
        }
        gz.write_all(&line).unwrap();
    }
    SnowMap::from_gz(NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(), gz.finish().unwrap())
}

/// A place on 100 degrees east (the far side of the pole from the grid's middle meridian, so near
/// the top of the grid, where a synthetic map can stop early), 2.86 N: the middle of row 999.
const LAT: f64 = 2.860_495_497;
const LON: f64 = 100.0;

fn at(lat_deg: f64, lon_deg: f64) -> Option<(usize, usize)> {
    grid_position(lat_deg.to_radians(), lon_deg.to_radians()).map(|(c, r)| (c as usize, r as usize))
}

#[test]
fn the_day_s_map_is_named_by_its_year_and_day_of_the_year() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
    assert_eq!(file_name(date), "ims2026338_1km_GIS_v1.3.tif.gz");
    assert_eq!(
        url(date),
        "https://noaadata.apps.nsidc.org/NOAA/G02156/GIS/1km/2026/ims2026338_1km_GIS_v1.3.tif.gz"
    );
    assert_eq!(file_name(NaiveDate::from_ymd_opt(2027, 1, 9).unwrap()), "ims2027009_1km_GIS_v1.3.tif.gz");
}

#[test]
fn places_fall_in_the_map_s_cells() {
    // Checked against 4 December 2026's map: KJAC, Jackson and the Teton crest under snow (4),
    // KBOS bare land (2), the sea off Boston (1).
    assert_eq!(at(43.607, -110.738), Some((9677, 16677)));
    assert_eq!(at(42.364, -71.005), Some((13110, 17483)));
    // The middle meridian runs straight down from the pole, which is the grid's centre.
    let (column, row) = grid_position(60f64.to_radians(), (-80f64).to_radians()).unwrap();
    assert!((column - 12_288.0).abs() < 1e-6, "{column}");
    assert!(row > 12_288.0);
    let pole = grid_position(90f64.to_radians(), 0.0).unwrap();
    assert!((pole.0 - 12_288.0).abs() < 1e-6 && (pole.1 - 12_288.0).abs() < 1e-6, "{pole:?}");
    assert_eq!(at(LAT, LON), Some((12_288, 999)));
    // The map is of the Northern Hemisphere.
    assert_eq!(at(-33.9, 151.2), None);
}

#[test]
fn a_window_lies_on_the_place_s_tangent_plane_north_up() {
    // Snow on every row south of the place (towards the grid's top edge, on this meridian) and
    // bare land north of it: the window's southern half is white, its northern bare, and the line
    // between thins over a cell or so.
    let split = 999;
    let map = synthetic(1_200, |_, row| if row < split { cell::SNOW } else { cell::LAND });
    let size = 64;
    let window = map.window(LAT.to_radians(), LON.to_radians(), size, 1_000.0).unwrap().unwrap();
    assert_eq!((window.size, window.cells.len(), window.cell_m), (size, size * size, 1_000.0));
    assert_eq!(window.date, NaiveDate::from_ymd_opt(2026, 12, 4).unwrap());
    let column: Vec<u8> = (0..size).map(|j| window.cells[j * size + size / 2]).collect();
    assert!(column[..size / 2 - 2].iter().all(|&c| c == 0), "north bare: {column:?}");
    assert!(column[size / 2 + 2..].iter().all(|&c| c == 255), "south white: {column:?}");
    assert!(
        column[size / 2 - 2..size / 2 + 2].iter().any(|&c| c > 0 && c < 255),
        "the edge thins: {column:?}"
    );
    // The anchor is on the ellipsoid at the place, with east and north its local axes.
    let g = from_ecef(window.anchor);
    assert!((g.lat.to_degrees() - LAT).abs() < 1e-9 && (g.lon.to_degrees() - LON).abs() < 1e-9);
    assert!(g.altitude.abs() < 1e-6);
    let dot = |a: Vec3, b: Vec3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    assert!((dot(window.east, window.east) - 1.0).abs() < 1e-12);
    assert!(dot(window.east, window.north).abs() < 1e-12);
    assert!(window.north[2] > 0.0, "north points up the Earth's axis");
}

#[test]
fn the_sea_neither_holds_snow_nor_thins_it_on_the_shore() {
    // All land under snow but a block of sea west of the place: snow runs right to the shore,
    // and the sea holds none.
    let (column, row) = at(LAT, LON).unwrap();
    let map = synthetic(1_200, |c, r| {
        // East is towards lower columns on this meridian, so the sea's block is at higher ones.
        if c > column + 3 && r.abs_diff(row) < 20 { cell::SEA } else { cell::SNOW }
    });
    let size = 32;
    let window = map.window(LAT.to_radians(), LON.to_radians(), size, 1_000.0).unwrap().unwrap();
    let middle: Vec<u8> = window.cells[(size / 2) * size..(size / 2 + 1) * size].to_vec();
    assert!(middle[size / 2..].iter().all(|&c| c == 255), "land to the east all white: {middle:?}");
    assert!(middle[..size / 2 - 6].iter().all(|&c| c == 0), "the sea to the west none: {middle:?}");
    let shore = middle.iter().rposition(|&c| c == 0).unwrap();
    assert_eq!(middle[shore + 1], 255, "no thinning at the shore: {middle:?}");
}

#[test]
fn a_map_in_another_layout_is_refused() {
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(b"II*\0\x08\0\0\0").unwrap();
    gz.write_all(&[0u8; 64]).unwrap();
    let map = SnowMap::from_gz(NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(), gz.finish().unwrap());
    let refused = map.window(LAT.to_radians(), LON.to_radians(), 8, 1_000.0);
    assert!(matches!(refused, Err(WorldError::SnowMap("unexpected layout"))), "{:?}", refused.err());
    // Cut short of the window's rows.
    let short = synthetic(10, |_, _| cell::SNOW);
    let refused = short.window(LAT.to_radians(), LON.to_radians(), 8, 1_000.0);
    assert!(matches!(refused, Err(WorldError::SnowMap("short map"))), "{:?}", refused.err());
}

#[test]
fn there_is_no_window_south_of_the_equator() {
    let map = synthetic(0, |_, _| cell::SNOW);
    assert!(map.window((-33.9f64).to_radians(), 151.2f64.to_radians(), 8, 1_000.0).unwrap().is_none());
}

/// The live map for 4 December 2026 (2.8 MB from NSIDC): Jackson Hole under snow, Boston bare.
/// Ignored by default, as it needs the network: `cargo test -p vfs-world -- --ignored snow`.
#[test]
#[ignore]
fn the_live_map_has_jackson_hole_under_snow_and_boston_bare() {
    let source = SnowSource::new(None);
    let map = source.map_for(NaiveDate::from_ymd_opt(2026, 12, 4).unwrap()).unwrap().unwrap();
    assert_eq!(map.date, NaiveDate::from_ymd_opt(2026, 12, 4).unwrap());
    let middle = |w: &SnowWindow| w.cells[(w.size / 2) * w.size + w.size / 2];
    let kjac = map.window(43.607f64.to_radians(), (-110.738f64).to_radians(), 64, 1_000.0).unwrap().unwrap();
    assert_eq!(middle(&kjac), 255);
    let kbos = map.window(42.3065f64.to_radians(), (-71.0905f64).to_radians(), 64, 1_000.0).unwrap().unwrap();
    assert_eq!(middle(&kbos), 0);
    // A full window, timed: `--nocapture` prints it.
    let start = std::time::Instant::now();
    let full =
        map.window(43.607f64.to_radians(), (-110.738f64).to_radians(), 1_024, 1_000.0).unwrap().unwrap();
    println!("1 024 km window round KJAC in {:?}: {:.0}% snowy", start.elapsed(), 100.0 * full.snowy_share());
    assert_eq!(middle(&full), 255);
}

/// The cache keeps only maps: one in another layout (a page served in a map's place) is dropped
/// and not used, and a map is used as it is, with no fetch.
#[test]
fn the_cache_holds_only_maps() {
    let root = std::env::temp_dir().join(format!("vfs-snow-cache-{}", std::process::id()));
    let date = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
    let path = root.join("snow/ims1km/2026").join(file_name(date));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let source = SnowSource::new(Some(root.clone()));
    std::fs::write(&path, b"<html>maintenance</html>").unwrap();
    assert!(source.day(date, false).unwrap().is_none());
    assert!(!path.exists(), "the page is dropped");
    let map = synthetic(4, |_, _| cell::SNOW);
    std::fs::write(&path, &map.gz).unwrap();
    assert_eq!(source.day(date, false).unwrap(), Some(map.gz));
    std::fs::remove_dir_all(&root).unwrap();
}

/// m8-cache-bounds.md gate 2: each map kept counts against the cache's budget, and the sweep
/// holds the folder to it, the oldest written first and a partial file never.
#[test]
fn the_cache_is_held_to_its_budget() {
    let root = std::env::temp_dir().join(format!("vfs-snow-budget-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let source = SnowSource::with_limit(Some(root.clone()), 100);
    let year = root.join(CACHE_DIR).join("2026");
    let written_at = |path: &std::path::Path, seconds: u64| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(
                std::fs::FileTimes::new()
                    .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds)),
            )
            .unwrap();
    };
    source.keep(&year.join("a.tif.gz"), &[1; 40]);
    source.keep(&year.join("b.tif.gz"), &[2; 40]);
    written_at(&year.join("a.tif.gz"), 1);
    written_at(&year.join("b.tif.gz"), 2);
    // A write in flight: counted, never removed.
    std::fs::write(year.join("c.partial"), [3; 10]).unwrap();
    // 130 bytes, over the 100.
    source.keep(&year.join("d.tif.gz"), &[4; 40]);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while year.join("a.tif.gz").exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert!(!year.join("a.tif.gz").exists(), "the oldest map is removed");
    for kept in ["b.tif.gz", "c.partial", "d.tif.gz"] {
        assert!(year.join(kept).exists(), "{kept} is kept");
    }
    std::fs::remove_dir_all(&root).unwrap();
}
