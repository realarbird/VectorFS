//! `cargo xtask seed <ICAO> [--from DIR]`: an airport's seed (docs/design/m8-offline-seed.md),
//! worked out from its recipe (`vfs_world::seed::recipe`). Each file is taken from `DIR`, a folder
//! in the seed's layout such as a warm cache root, or else fetched; each must read as the app
//! reads it. It writes `crates/vfs-world/data/seed/<ICAO>/manifest.json`, which lists each file's
//! path under the seed, source URL, byte range, size and SHA-256, and keeps each WorldCover
//! square's header beside it at its seed path, so the recipe check needs no network.
//!
//! `cargo xtask package` builds the seed from the manifest ([`package_files`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vfs_world::airports::{Airport, find_airport};
use vfs_world::landcover::{Cog, Header, Square};
use vfs_world::seed::recipe::{self, SeedFile};
use vfs_world::seed::{Network, check};

use crate::package::sha256;
use crate::root;

/// The airports whose seeds the package carries: only KJAC is promised.
pub(crate) const SEEDS: [&str; 1] = ["KJAC"];

/// One file of a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its path under the seed, `/` between folders.
    pub path: String,
    pub url: String,
    /// The byte range of `url` it is: start and length.
    pub range: Option<(u64, u64)>,
    pub bytes: u64,
    pub sha256: String,
}

/// An airport's seed folder in the repository: its manifest and its headers.
pub(crate) fn folder(repo: &Path, icao: &str) -> PathBuf {
    repo.join("crates").join("vfs-world").join("data").join("seed").join(icao)
}

pub(crate) fn read_manifest(repo: &Path, icao: &str) -> Result<Vec<Entry>, String> {
    let path = folder(repo, icao).join("manifest.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if manifest["airport"] != icao {
        return Err(format!("{} isn't {icao}'s", path.display()));
    }
    let bad = |what: &str| format!("{}: a file's {what}", path.display());
    manifest["files"]
        .as_array()
        .ok_or_else(|| bad("list"))?
        .iter()
        .map(|file| {
            let text = |key: &str| file[key].as_str().map(str::to_owned).ok_or_else(|| bad(key));
            let range = match &file["range"] {
                Value::Null => None,
                Value::Array(pair) => match pair.as_slice() {
                    [start, length] => Some((
                        start.as_u64().ok_or_else(|| bad("range"))?,
                        length.as_u64().ok_or_else(|| bad("range"))?,
                    )),
                    _ => return Err(bad("range")),
                },
                _ => return Err(bad("range")),
            };
            Ok(Entry {
                path: text("path")?,
                url: text("url")?,
                range,
                bytes: file["bytes"].as_u64().ok_or_else(|| bad("bytes"))?,
                sha256: text("sha256")?,
            })
        })
        .collect()
}

/// The airport the recipe takes, by its ICAO code only.
fn airport(icao: &str) -> Result<Airport, String> {
    find_airport(icao).filter(|a| a.icao == icao).ok_or_else(|| format!("{icao} isn't in the airport table"))
}

/// A square's layout from its header's bytes.
fn layout_of(header: &[u8]) -> Result<Cog, String> {
    match Cog::parse(header).map_err(|e| e.to_string())? {
        Header::Cog(cog) => Ok(cog),
        Header::Short(_) => Err("a header cut short".to_owned()),
    }
}

/// Each square's header and layout, or none where WorldCover has no map of it.
type Headers = BTreeMap<Square, Option<(Vec<u8>, Cog)>>;

/// The square a land-cover file belongs to.
fn square(file: SeedFile) -> Option<Square> {
    match file {
        SeedFile::Elevation(_) => None,
        SeedFile::Header(square) | SeedFile::Absent(square) | SeedFile::Block(square, _) => Some(square),
    }
}

/// `cargo xtask seed <ICAO> [--from DIR]`.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut icao = None;
    let mut from = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--from" => from = Some(PathBuf::from(rest.next().ok_or("--from needs a folder")?)),
            _ if icao.is_none() && !arg.starts_with('-') => icao = Some(arg.clone()),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let icao = icao.ok_or("usage: cargo xtask seed <ICAO> [--from DIR]")?;
    let airport = airport(&icao)?;
    let repo = root();
    let network = Network::default();
    let local = |path: &str| from.as_ref().and_then(|from| fs::read(from.join(path)).ok());
    let (mut taken, mut fetched) = (0_usize, 0_usize);

    // Each square's header, as the cache keeps it, or none where it has no map.
    let headers: RefCell<Headers> = RefCell::default();
    let layout = |square: Square| -> Result<Option<Cog>, vfs_world::error::WorldError> {
        if let Some(had) = headers.borrow().get(&square) {
            return Ok(had.as_ref().map(|(_, cog)| cog.clone()));
        }
        let header = if local(&SeedFile::Absent(square).path()).is_some() {
            None
        } else if let Some(bytes) = local(&SeedFile::Header(square).path()) {
            let cog = layout_of(&bytes).map_err(vfs_world::error::WorldError::Fetch)?;
            Some((bytes, cog))
        } else {
            network.header(square)?
        };
        let cog = header.as_ref().map(|(_, cog)| cog.clone());
        headers.borrow_mut().insert(square, header);
        Ok(cog)
    };
    let files = recipe::recipe(&airport, &layout).map_err(|e| format!("the recipe: {e}"))?;
    let headers = headers.into_inner();

    let mut entries = Vec::new();
    for &file in &files {
        let path = file.path();
        let cog = square(file).and_then(|square| headers.get(&square)?.as_ref().map(|(_, cog)| cog));
        let bytes = match file {
            SeedFile::Header(square) => {
                headers[&square].as_ref().expect("a header the recipe read").0.clone()
            }
            SeedFile::Absent(_) => Vec::new(),
            SeedFile::Elevation(_) | SeedFile::Block(..) => match local(&path) {
                Some(bytes) => {
                    taken += 1;
                    bytes
                }
                None => {
                    fetched += 1;
                    network.get(file, cog).map_err(|e| format!("{path}: {e}"))?
                }
            },
        };
        check(file, &bytes, cog).map_err(|e| format!("{path} doesn't read: {e}"))?;
        let range = match file {
            SeedFile::Header(_) => Some((0, bytes.len() as u64)),
            SeedFile::Block(_, block) => {
                let cog = cog.expect("a block's square has a map");
                Some((cog.offsets[block], cog.lengths[block]))
            }
            SeedFile::Elevation(_) | SeedFile::Absent(_) => None,
        };
        entries.push(Entry {
            path,
            url: file.url(),
            range,
            bytes: bytes.len() as u64,
            sha256: sha256(&bytes),
        });
    }
    // The list written is the recipe's, path for path, or nothing is written.
    let listed: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    let recipe: Vec<String> = files.iter().map(SeedFile::path).collect();
    if listed != recipe {
        return Err("the manifest's list differs from the recipe's: nothing written".to_owned());
    }

    let folder = folder(&repo, &icao);
    for (square, header) in &headers {
        if let Some((bytes, _)) = header {
            let path = folder.join(SeedFile::Header(*square).path());
            fs::create_dir_all(path.parent().expect("a header's folder"))
                .and_then(|()| fs::write(&path, bytes))
                .map_err(|e| format!("can't write {}: {e}", path.display()))?;
        }
    }
    let manifest = json!({
        "airport": icao,
        "design": "docs/design/m8-offline-seed.md",
        "recipe": {
            "rings_m": recipe::RINGS.iter().map(|&(zoom, metres)| json!([zoom, metres])).collect::<Vec<_>>(),
            "path_zoom": recipe::PATH_ZOOM,
            "path_band_m": recipe::PATH_BAND,
            "approach_m": recipe::APPROACH,
            "land_cover_zoom": recipe::LAND_COVER_ZOOM,
        },
        "files": entries.iter().map(|e| json!({
            "path": e.path,
            "url": e.url,
            "range": e.range.map(|(start, length)| json!([start, length])),
            "bytes": e.bytes,
            "sha256": e.sha256,
        })).collect::<Vec<_>>(),
    });
    let path = folder.join("manifest.json");
    let text = serde_json::to_string_pretty(&manifest).expect("a manifest is JSON") + "\n";
    fs::write(&path, text).map_err(|e| format!("can't write {}: {e}", path.display()))?;
    let total: u64 = entries.iter().map(|e| e.bytes).sum();
    eprintln!(
        "{icao}'s seed: {} files, {:.1} MiB ({taken} from {}, {fetched} fetched): {}",
        entries.len(),
        total as f64 / f64::from(1 << 20),
        from.as_ref().map_or("nowhere".into(), |f| f.display().to_string()),
        path.display()
    );
    Ok(())
}

/// Each seed file the package carries, by its path under the seed, with its bytes and the source
/// its manifest names: from `from` (a folder in the seed's layout, such as a warm cache root),
/// else the header kept beside the manifest, else fetched. Each must match its manifest's size
/// and SHA-256, or packaging fails.
pub(crate) fn package_files(
    repo: &Path,
    from: Option<&Path>,
) -> Result<Vec<(String, Vec<u8>, String)>, String> {
    let network = Network::default();
    let mut files: BTreeMap<String, (Vec<u8>, String)> = BTreeMap::new();
    let (mut taken, mut kept_used, mut fetched) = (0_usize, 0_usize, 0_usize);
    for icao in SEEDS {
        let kept = folder(repo, icao);
        for entry in read_manifest(repo, icao)? {
            let (bytes, had) = if entry.bytes == 0 && entry.range.is_none() {
                (Vec::new(), "nothing: an empty marker".to_owned())
            } else if let Some(bytes) = from.and_then(|from| fs::read(from.join(&entry.path)).ok()) {
                taken += 1;
                (bytes, format!("{}", from.map_or(PathBuf::new(), |f| f.join(&entry.path)).display()))
            } else if let Ok(bytes) = fs::read(kept.join(&entry.path)) {
                kept_used += 1;
                (bytes, format!("{}", kept.join(&entry.path).display()))
            } else {
                fetched += 1;
                let bytes =
                    network.fetch(&entry.url, entry.range).map_err(|e| format!("{}: {e}", entry.path))?;
                (bytes, entry.url.clone())
            };
            if bytes.len() as u64 != entry.bytes || sha256(&bytes) != entry.sha256 {
                return Err(format!("seed file {} from {had} doesn't match {icao}'s manifest", entry.path));
            }
            let range =
                entry.range.map_or(String::new(), |(start, length)| format!(" bytes {start}+{length}"));
            files.insert(entry.path, (bytes, format!("seed {icao}: {}{range}", entry.url)));
        }
    }
    eprintln!(
        "seed: {} files, each matching its manifest ({taken} from --seed-from, {kept_used} kept beside \
         the manifest, {fetched} fetched)",
        files.len()
    );
    Ok(files.into_iter().map(|(path, (bytes, source))| (path, bytes, source)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vfs_world::tiles::TileKey;

    /// The committed manifest, and each square's layout from the header kept beside it, checked
    /// against the manifest's hash.
    fn manifest() -> (Vec<Entry>, BTreeMap<Square, Option<Cog>>) {
        let repo = root();
        let entries = read_manifest(&repo, "KJAC").unwrap();
        let mut layouts = BTreeMap::new();
        for entry in &entries {
            let file =
                entry.path.strip_prefix("worldcover/v200/").map(|rest| rest.split('/').collect::<Vec<_>>());
            if let Some([name, kind, ..]) = file.as_deref() {
                let square = parse_square(name);
                match *kind {
                    "header" => {
                        let bytes = fs::read(folder(&repo, "KJAC").join(&entry.path)).unwrap();
                        assert_eq!(sha256(&bytes), entry.sha256, "the kept header is the manifest's");
                        layouts.insert(square, Some(layout_of(&bytes).unwrap()));
                    }
                    "absent" => {
                        layouts.insert(square, None);
                    }
                    _ => {}
                }
            }
        }
        (entries, layouts)
    }

    fn parse_square(name: &str) -> Square {
        let (lat, lon) = name.split_at(3);
        let sign = |c: char, negative: char| if c == negative { -1 } else { 1 };
        Square {
            south: sign(lat.chars().next().unwrap(), 'S') * lat[1..].parse::<i32>().unwrap(),
            west: sign(lon.chars().next().unwrap(), 'W') * lon[1..].parse::<i32>().unwrap(),
        }
    }

    fn kjac() -> Airport {
        airport("KJAC").unwrap()
    }

    /// The manifest's elevation tiles.
    fn tiles(entries: &[Entry]) -> BTreeSet<TileKey> {
        entries
            .iter()
            .filter_map(|e| {
                let rest = e.path.strip_prefix("terrarium/")?;
                let [z, x, y] = rest.split('/').map(|n| n.parse::<u32>().unwrap()).collect::<Vec<_>>()[..]
                else {
                    panic!("{}", e.path)
                };
                Some(TileKey::new(z as u8, x, y).unwrap())
            })
            .collect()
    }

    /// m8-offline-seed.md gate 1: the list the recipe computes is the manifest's, path for path,
    /// and each file's URL and range are its own.
    #[test]
    fn gate_1_the_manifest_is_the_recipe_s_list() {
        let (entries, layouts) = manifest();
        let layout = |square: Square| Ok(layouts.get(&square).cloned().expect("a square the manifest keeps"));
        let files = recipe::recipe(&kjac(), &layout).unwrap();
        let computed: Vec<String> = files.iter().map(SeedFile::path).collect();
        let listed: Vec<String> = entries.iter().map(|e| e.path.clone()).collect();
        assert_eq!(computed, listed);
        for (file, entry) in files.iter().zip(&entries) {
            assert_eq!(entry.url, file.url(), "{}", entry.path);
            assert_eq!(entry.sha256.len(), 64);
            match *file {
                SeedFile::Block(square, block) => {
                    let cog = layouts[&square].as_ref().unwrap();
                    assert_eq!(entry.range, Some((cog.offsets[block], cog.lengths[block])), "{}", entry.path);
                    assert_eq!(entry.bytes, cog.lengths[block]);
                }
                SeedFile::Header(_) => assert_eq!(entry.range, Some((0, entry.bytes))),
                SeedFile::Elevation(_) => assert_eq!(entry.range, None),
                SeedFile::Absent(_) => assert_eq!((entry.range, entry.bytes), (None, 0)),
            }
        }
        let land = entries.iter().filter(|e| e.path.starts_with("worldcover/")).count();
        assert!(land > 1, "the seed holds land cover: {land} files");
    }

    /// Metres between two points, radians, on a sphere: independent of the recipe's plane.
    fn haversine(a: (f64, f64), b: (f64, f64)) -> f64 {
        let (dlat, dlon) = (b.0 - a.0, b.1 - a.1);
        let h = (dlat / 2.0).sin().powi(2) + a.0.cos() * b.0.cos() * (dlon / 2.0).sin().powi(2);
        2.0 * 6_371_008.8 * h.sqrt().asin()
    }

    /// A tile's centre, radians, and its diagonal, metres.
    fn centre(key: TileKey) -> ((f64, f64), f64) {
        let n = f64::from(1_u32 << key.z);
        let lat = |y: f64| (std::f64::consts::PI * (1.0 - 2.0 * y / n)).sinh().atan();
        let lon = |x: f64| x / n * 2.0 * std::f64::consts::PI - std::f64::consts::PI;
        let (x, y) = (f64::from(key.x), f64::from(key.y));
        let centre = (lat(y + 0.5), lon(x + 0.5));
        (centre, haversine((lat(y), lon(x)), (lat(y + 1.0), lon(x + 1.0))))
    }

    /// Points every 5 m along each promised path, radians.
    fn along_paths() -> Vec<(f64, f64)> {
        let mut points = Vec::new();
        for path in recipe::promised_paths(&kjac()) {
            for pair in path.windows(2) {
                let steps = (haversine(pair[0], pair[1]) / 5.0).ceil() as usize;
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    points.push((
                        pair[0].0 + t * (pair[1].0 - pair[0].0),
                        pair[0].1 + t * (pair[1].1 - pair[0].1),
                    ));
                }
            }
        }
        points
    }

    /// Gate 1: every zoom 14 tile a promised path crosses has its eight neighbours in the list,
    /// found by walking the paths, not by the recipe's geometry.
    #[test]
    fn gate_1_the_neighbour_rule_holds() {
        let (entries, _) = manifest();
        let listed = tiles(&entries);
        let crossed: BTreeSet<TileKey> = along_paths()
            .into_iter()
            .map(|(lat, lon)| TileKey::at(lat, lon, recipe::PATH_ZOOM).unwrap())
            .collect();
        assert!(crossed.len() > 5, "{} tiles crossed", crossed.len());
        for tile in &crossed {
            assert!(listed.contains(tile), "{} is crossed but not listed", tile.name());
            for neighbour in tile.neighbours() {
                assert!(
                    listed.contains(&neighbour),
                    "{}'s neighbour {} isn't listed",
                    tile.name(),
                    neighbour.name()
                );
            }
        }
    }

    /// Gate 1: every zoom 10 to 13 tile within its distance is listed, and no tile lies beyond the
    /// largest distance plus one tile; measured from each tile's centre on a sphere.
    #[test]
    fn gate_1_the_rings_are_whole_and_go_no_further() {
        let (entries, _) = manifest();
        let listed = tiles(&entries);
        let kjac = kjac();
        let reference = (kjac.lat, kjac.lon);
        for (zoom, distance) in recipe::RINGS {
            // Every tile whose centre is within the distance: its nearest point is too.
            let middle = TileKey::at(kjac.lat, kjac.lon, zoom).unwrap();
            let span = 8_i64;
            for dx in -span..=span {
                for dy in -span..=span {
                    let key = TileKey::new(
                        zoom,
                        (i64::from(middle.x) + dx) as u32,
                        (i64::from(middle.y) + dy) as u32,
                    )
                    .unwrap();
                    let (centre, _) = centre(key);
                    if haversine(reference, centre) <= distance {
                        assert!(
                            listed.contains(&key),
                            "{} is within {distance} m but not listed",
                            key.name()
                        );
                    }
                }
            }
            // And none listed beyond the distance plus one tile.
            for key in listed.iter().filter(|k| k.z == zoom) {
                let (centre, diagonal) = centre(*key);
                assert!(haversine(reference, centre) <= distance + diagonal, "{} is too far", key.name());
            }
        }
        let largest = recipe::RINGS.iter().map(|&(_, d)| d).fold(0.0, f64::max);
        let (_, one_tile) = centre(TileKey::at(kjac.lat, kjac.lon, 10).unwrap());
        for key in &listed {
            let (centre, _) = centre(*key);
            assert!(haversine(reference, centre) <= largest + one_tile, "{} is beyond the rings", key.name());
        }
        // The paths' tiles lie within the band plus one tile of a path.
        let points = along_paths();
        for key in listed.iter().filter(|k| k.z == recipe::PATH_ZOOM) {
            let (centre, diagonal) = centre(*key);
            let nearest = points.iter().map(|&p| haversine(p, centre)).fold(f64::INFINITY, f64::min);
            assert!(
                nearest <= recipe::PATH_BAND + diagonal,
                "{} is {nearest:.0} m from the paths",
                key.name()
            );
        }
        let zooms: BTreeSet<u8> = listed.iter().map(|k| k.z).collect();
        assert_eq!(zooms, BTreeSet::from([10, 11, 12, 13, 14]));
    }
}
