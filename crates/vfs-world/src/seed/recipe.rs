//! The seed's recipe (m8-offline-seed.md, "Step 1: what the seed holds"): the files an airport's
//! seed holds, worked out from the airport alone, so a seed is defined by its recipe and not by
//! the files of a run.
//! - Elevation, zooms 10 to 13: every Terrarium tile within [`RINGS`]' distance of the airport's
//!   reference point.
//! - Elevation, zoom 14: every tile within [`PATH_BAND`] of the promised paths, and the eight
//!   neighbours of every tile a path crosses.
//! - Land cover: WorldCover's header (or `absent` marker) for each square, and every block, that
//!   [`build_tile`] reads for the land-cover tiles at [`CLASS_ZOOM`] over the zoom 13 area.
//!
//! A promised path runs from a runway end's approach start ([`APPROACH`] before its threshold),
//! through its threshold and the other end's, to the other end's approach start.
//!
//! Distances are taken in a plane about the reference point, by the WGS84 radii at its latitude
//! ([`metres_per_radian`]), with the deterministic functions the app's geometry uses, so every
//! platform computes the same list. A tile is within a distance when its nearest point is.

use crate::airports::{Airport, Runway, approach_point, metres_per_radian};
use crate::error::WorldError;
use crate::landcover::{self, Blocks, CLASS_ZOOM, Cog, Square, build_tile};
use crate::stream::{TERRARIUM_DIR, TERRARIUM_URL};
use crate::tiles::{CONTACT_ZOOM, TileKey, inverse_mercator_v};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// Elevation's zooms 10 to 13, each with the distance of the reference point its tiles lie
/// within, metres (set D's, as measured: m8-package.md).
pub const RINGS: [(u8, f64); 4] = [(13, 12_000.0), (12, 25_000.0), (11, 50_000.0), (10, 100_000.0)];
/// The promised paths' zoom: the contact zoom, whose tiles `may_start` needs.
pub const PATH_ZOOM: u8 = CONTACT_ZOOM;
/// How far either side of a promised path its tiles lie within, metres.
pub const PATH_BAND: f64 = 2_000.0;
/// How far before its threshold a promised path starts: the approach start's 3 NM, metres.
pub const APPROACH: f64 = 3.0 * 1852.0;
/// The zoom whose area the land cover covers: the zoom 13 ring.
pub const LAND_COVER_ZOOM: u8 = 13;
/// How near a runway's far end the other end's threshold must be to be taken as that end, metres.
const SAME_END: f64 = 50.0;

const _: () = assert!(CLASS_ZOOM == LAND_COVER_ZOOM, "the land cover's area is the zoom 13 ring");

/// One file of a seed, by what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SeedFile {
    /// A Terrarium tile.
    Elevation(TileKey),
    /// A WorldCover square's header, as the cache keeps it.
    Header(Square),
    /// The marker for a square WorldCover has no map of.
    Absent(Square),
    /// A WorldCover block's compressed bytes, as the cache keeps them.
    Block(Square, usize),
}

impl SeedFile {
    /// Its path under the seed, which is its path under the cache: `terrarium/<z>/<x>/<y>` or
    /// `worldcover/v200/<square>/<name>`, with `/` between folders.
    pub fn path(&self) -> String {
        let land = |square: Square, name: &str| format!("{}/{}/{name}", landcover::CACHE_DIR, square.name());
        match *self {
            Self::Elevation(key) => format!("{TERRARIUM_DIR}/{}/{}/{}", key.z, key.x, key.y),
            Self::Header(square) => land(square, "header"),
            Self::Absent(square) => land(square, "absent"),
            Self::Block(square, block) => land(square, &format!("blocks/{block}")),
        }
    }

    /// The URL it comes from.
    pub fn url(&self) -> String {
        match *self {
            Self::Elevation(key) => TERRARIUM_URL
                .replace("{z}", &key.z.to_string())
                .replace("{x}", &key.x.to_string())
                .replace("{y}", &key.y.to_string()),
            Self::Header(square) | Self::Absent(square) | Self::Block(square, _) => {
                landcover::URL.replace("{grid}", &square.name())
            }
        }
    }
}

/// A seed's files for `airport`, sorted by path. `layout` gives a WorldCover square's layout, or
/// `None` where it has no map: from the network, a cache, or a header kept with the manifest.
pub fn recipe(
    airport: &Airport,
    layout: &dyn Fn(Square) -> Result<Option<Cog>, WorldError>,
) -> Result<Vec<SeedFile>, WorldError> {
    let mut files: BTreeSet<SeedFile> = elevation(airport)?.into_iter().map(SeedFile::Elevation).collect();
    files.extend(land_cover(airport, layout)?);
    let mut files: Vec<SeedFile> = files.into_iter().collect();
    files.sort_by_key(SeedFile::path);
    Ok(files)
}

/// The elevation tiles of `airport`'s seed.
pub fn elevation(airport: &Airport) -> Result<BTreeSet<TileKey>, WorldError> {
    let plane = Plane::new(airport.lat, airport.lon);
    let mut tiles = BTreeSet::new();
    for (zoom, distance) in RINGS {
        tiles.extend(plane.tiles_near(zoom, &[[0.0, 0.0]], distance)?);
    }
    for path in promised_paths(airport) {
        let path: Vec<[f64; 2]> = path.iter().map(|&(lat, lon)| plane.point(lat, lon)).collect();
        tiles.extend(plane.tiles_near(PATH_ZOOM, &path, PATH_BAND)?);
        for crossed in plane.tiles_near(PATH_ZOOM, &path, 0.0)? {
            tiles.extend(crossed.neighbours());
        }
    }
    Ok(tiles)
}

/// The land-cover tiles at [`CLASS_ZOOM`] over the zoom 13 area: the zoom 13 ring's tiles.
pub fn land_cover_tiles(airport: &Airport) -> Result<BTreeSet<TileKey>, WorldError> {
    let (_, distance) = RINGS.into_iter().find(|&(zoom, _)| zoom == LAND_COVER_ZOOM).expect("a zoom 13 ring");
    Plane::new(airport.lat, airport.lon).tiles_near(LAND_COVER_ZOOM, &[[0.0, 0.0]], distance)
}

/// The land cover's files of `airport`'s seed: what [`build_tile`] reads for each of
/// [`land_cover_tiles`].
pub fn land_cover(
    airport: &Airport,
    layout: &dyn Fn(Square) -> Result<Option<Cog>, WorldError>,
) -> Result<BTreeSet<SeedFile>, WorldError> {
    let tiles = land_cover_tiles(airport)?;
    // Each square a tile's pixels can fall in holds one of its corners, a tile being far smaller
    // than a square, so their layouts are had first, and only those read are recorded.
    let mut cogs = HashMap::new();
    for &key in &tiles {
        let n = f64::from(1_u32 << key.z);
        for (x, y) in [(key.x, key.y), (key.x + 1, key.y), (key.x, key.y + 1), (key.x + 1, key.y + 1)] {
            let lat = inverse_mercator_v(f64::from(y) / n).to_degrees();
            let lon = f64::from(x) / n * 360.0 - 180.0;
            let square = Square::at(lat.clamp(-90.0, 89.999_999), lon.clamp(-180.0, 179.999_999));
            if let std::collections::hash_map::Entry::Vacant(entry) = cogs.entry(square) {
                entry.insert(layout(square)?.map(Arc::new));
            }
        }
    }
    let recorder = Recorder { cogs, read: Mutex::default(), empty: Mutex::default() };
    for key in tiles {
        build_tile(key, &recorder)?;
    }
    Ok(recorder.read.into_inner().unwrap_or_else(|p| p.into_inner()))
}

/// Each promised path of `airport`, as points (latitude, longitude), radians: from each runway
/// end's approach start, through its threshold and the other end's, to the other end's approach
/// start. A runway end with no other end listed runs to its far end.
pub fn promised_paths(airport: &Airport) -> Vec<Vec<(f64, f64)>> {
    let at = |runway: &Runway, distance: f64| {
        let point = approach_point(runway, distance);
        (point.lat, point.lon)
    };
    airport
        .runways
        .iter()
        .map(|runway| {
            let mut path = vec![at(runway, APPROACH), at(runway, 0.0)];
            let plane = Plane::new(runway.end_lat, runway.end_lon);
            let other = airport.runways.iter().find(|other| {
                let [x, y] = plane.point(other.lat, other.lon);
                !std::ptr::eq(*other, runway) && x.hypot(y) <= SAME_END
            });
            match other {
                Some(other) => path.extend([at(other, 0.0), at(other, APPROACH)]),
                None => path.push((runway.end_lat, runway.end_lon)),
            }
            path
        })
        .collect()
}

/// A plane about a point: metres east and north, by the WGS84 radii at its latitude.
struct Plane {
    lat: f64,
    lon: f64,
    north: f64,
    east: f64,
}

impl Plane {
    fn new(lat: f64, lon: f64) -> Self {
        let [north, east] = metres_per_radian(lat);
        Self { lat, lon, north, east }
    }

    /// A point's place, metres east and north.
    fn point(&self, lat: f64, lon: f64) -> [f64; 2] {
        [(lon - self.lon) * self.east, (lat - self.lat) * self.north]
    }

    /// A tile's corners' places: west, south, east, north.
    fn tile(&self, key: TileKey) -> [f64; 4] {
        let n = f64::from(1_u32 << key.z);
        let lon = |x: u32| (f64::from(x) / n) * 2.0 * std::f64::consts::PI - std::f64::consts::PI;
        let lat = |y: u32| inverse_mercator_v(f64::from(y) / n);
        let [west, south] = self.point(lat(key.y + 1), lon(key.x));
        let [east, north] = self.point(lat(key.y), lon(key.x + 1));
        [west, south, east, north]
    }

    /// The tiles at `zoom` whose nearest point is within `distance` of the path through `points`
    /// (one point, or a line through several).
    fn tiles_near(
        &self,
        zoom: u8,
        points: &[[f64; 2]],
        distance: f64,
    ) -> Result<BTreeSet<TileKey>, WorldError> {
        let (mut west, mut south, mut east, mut north) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &[x, y] in points {
            (west, south, east, north) = (west.min(x), south.min(y), east.max(x), north.max(y));
        }
        let lat = |y: f64| self.lat + y / self.north;
        let lon = |x: f64| self.lon + x / self.east;
        let north_west = TileKey::at(lat(north + distance), lon(west - distance), zoom)?;
        let south_east = TileKey::at(lat(south - distance), lon(east + distance), zoom)?;
        let mut tiles = BTreeSet::new();
        for x in north_west.x..=south_east.x {
            for y in north_west.y..=south_east.y {
                let key = TileKey::new(zoom, x, y)?;
                if distance_to_path(self.tile(key), points) <= distance {
                    tiles.insert(key);
                }
            }
        }
        Ok(tiles)
    }
}

/// The distance from a rectangle (west, south, east, north) to a path: a point, or the line
/// through several. Zero where the path enters it.
fn distance_to_path(rect: [f64; 4], points: &[[f64; 2]]) -> f64 {
    match points {
        [] => f64::INFINITY,
        [point] => distance_to_point(rect, *point),
        _ => points
            .windows(2)
            .map(|pair| distance_to_segment(rect, pair[0], pair[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

fn distance_to_point([west, south, east, north]: [f64; 4], [x, y]: [f64; 2]) -> f64 {
    let dx = (west - x).max(x - east).max(0.0);
    let dy = (south - y).max(y - north).max(0.0);
    dx.hypot(dy)
}

fn distance_to_segment(rect: [f64; 4], a: [f64; 2], b: [f64; 2]) -> f64 {
    if crosses(rect, a, b) {
        return 0.0;
    }
    let [west, south, east, north] = rect;
    let corners = [[west, south], [east, south], [east, north], [west, north]];
    corners
        .into_iter()
        .map(|corner| point_to_segment(corner, a, b))
        .chain([distance_to_point(rect, a), distance_to_point(rect, b)])
        .fold(f64::INFINITY, f64::min)
}

/// Whether the segment from `a` to `b` enters the rectangle, by clipping it to each side in turn.
fn crosses([west, south, east, north]: [f64; 4], a: [f64; 2], b: [f64; 2]) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (p, q) in [(-dx, a[0] - west), (dx, east - a[0]), (-dy, a[1] - south), (dy, north - a[1])] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 { enter = enter.max(t) } else { leave = leave.min(t) }
        }
    }
    enter <= leave
}

fn point_to_segment(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    };
    (point[0] - (a[0] + t * dx)).hypot(point[1] - (a[1] + t * dy))
}

/// A land-cover source that records what [`build_tile`] reads: the squares' layouts, had before,
/// and each block as one of no data, since only which blocks are read matters.
struct Recorder {
    cogs: HashMap<Square, Option<Arc<Cog>>>,
    read: Mutex<BTreeSet<SeedFile>>,
    /// A compressed block of no data, by block size.
    empty: Mutex<HashMap<(u32, u32), Vec<u8>>>,
}

impl Blocks for Recorder {
    fn cog(&self, square: Square) -> Result<Option<Arc<Cog>>, WorldError> {
        let cog = self.cogs.get(&square).ok_or(WorldError::Tile("land cover: a square not had first"))?;
        let file = if cog.is_some() { SeedFile::Header(square) } else { SeedFile::Absent(square) };
        self.read.lock().unwrap_or_else(|p| p.into_inner()).insert(file);
        Ok(cog.clone())
    }

    fn block(&self, square: Square, cog: &Cog, block: usize) -> Result<Vec<u8>, WorldError> {
        landcover::block_range(cog, block)?;
        self.read.lock().unwrap_or_else(|p| p.into_inner()).insert(SeedFile::Block(square, block));
        let mut empty = self.empty.lock().unwrap_or_else(|p| p.into_inner());
        let bytes = empty.entry((cog.block_width, cog.block_height)).or_insert_with(|| {
            use std::io::Write;
            let raw = vec![0_u8; (cog.block_width * cog.block_height) as usize];
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(&raw).and_then(|()| z.finish()).expect("compressing in memory")
        });
        Ok(bytes.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airports::find_airport;

    fn square() -> [f64; 4] {
        [0.0, 0.0, 10.0, 10.0]
    }

    #[test]
    fn a_rectangle_s_distance_to_a_point_or_line() {
        assert_eq!(distance_to_path(square(), &[[5.0, 5.0]]), 0.0);
        assert_eq!(distance_to_path(square(), &[[13.0, 14.0]]), 5.0);
        assert_eq!(distance_to_path(square(), &[[-3.0, 5.0]]), 3.0);
        // Through it, past a corner, and alongside.
        assert_eq!(distance_to_path(square(), &[[-5.0, 5.0], [15.0, 5.0]]), 0.0);
        assert!((distance_to_path(square(), &[[0.0, 22.0], [22.0, 0.0]]) - 2.0_f64.sqrt()).abs() < 1e-12);
        assert_eq!(distance_to_path(square(), &[[-5.0, 12.0], [15.0, 12.0]]), 2.0);
        // A line whose ends are far but which passes near: the second leg passes 1 m away.
        assert_eq!(distance_to_path(square(), &[[30.0, 30.0], [11.0, 30.0], [11.0, -30.0]]), 1.0);
    }

    #[test]
    fn kjac_s_promised_paths_run_from_approach_start_to_approach_start() {
        let kjac = find_airport("KJAC").unwrap();
        let paths = promised_paths(&kjac);
        assert_eq!(paths.len(), 2);
        let plane = Plane::new(kjac.lat, kjac.lon);
        for path in &paths {
            assert_eq!(path.len(), 4);
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| plane.point(path[i].0, path[i].1));
            let length = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
            assert!((length(a, b) - APPROACH).abs() < 1.0);
            assert!((length(c, d) - APPROACH).abs() < 1.0);
            assert!((length(b, c) - kjac.runways[0].length).abs() < 1.0);
        }
        // The same line, each way.
        assert_eq!(paths[0].first(), paths[1].last());
    }
}
