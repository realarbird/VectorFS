//! `cargo xtask airports`: the airport database (docs/design/m8-every-airport.md), made from
//! pinned files and from what the elevation tiles say of the ground.
//! - `airports [--from DIR] [--check]` writes `airports.bin` and its manifest, or with `--check`
//!   compares them with the ones there. The pinned files are taken from `DIR`, or else fetched;
//!   the FAA's isn't needed, only what's kept of it.
//! - `airports faa [--from DIR] [--check]` does the same for `faa.csv.gz`, what the rules read of
//!   the FAA's zip.
//! - `airports ground --tiles DIR [--from DIR] [--check]` does the same for `ground.csv.gz`, the
//!   tiles taken from `DIR` (`<z>/<x>/<y>`), or else fetched into it.
//! - `airports dump --runways FILE --airports FILE` writes what `airports.bin` holds in the form
//!   `scripts/airports/reference.py` writes its own answer.

mod ground;
pub mod rules;
pub mod sources;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vfs_world::catalogue::table::{self, Kind, Table};
use vfs_world::geoid::Geoid;

use crate::package::sha256;
use crate::root;
use rules::Counts;

/// The most the database may add to the app.
const MOST_BYTES: usize = 1 << 20;

fn folder() -> PathBuf {
    root().join("crates/vfs-world/data/airports")
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))
}

/// Writes `bytes`, or with `check` compares them with what's there.
pub fn put(path: &Path, bytes: &[u8], check: bool) -> Result<(), String> {
    if check {
        return if read(path)? == bytes {
            eprintln!("{} is as made", path.display());
            Ok(())
        } else {
            Err(format!("{} isn't what the recipe makes", path.display()))
        };
    }
    fs::create_dir_all(path.parent().expect("a file's folder"))
        .and_then(|()| fs::write(path, bytes))
        .map_err(|e| format!("can't write {}: {e}", path.display()))?;
    eprintln!("{}: {} bytes", path.display(), bytes.len());
    Ok(())
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut flags: BTreeMap<&str, PathBuf> = BTreeMap::new();
    let (mut what, mut check) = ("table", false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "faa" | "ground" | "dump" => what = arg,
            "--check" => check = true,
            "--from" | "--tiles" | "--runways" | "--airports" => {
                let path = rest.next().ok_or_else(|| format!("{arg} needs a path"))?;
                flags.insert(arg, PathBuf::from(path));
            }
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    let from = flags.get("--from").map(PathBuf::as_path);
    match what {
        "ground" => make_ground(from, flags.get("--tiles").ok_or("ground needs --tiles DIR")?, check),
        "faa" => make_extract(from, check),
        "dump" => dump(flags.get("--runways"), flags.get("--airports")),
        _ => make_table(from, check),
    }
}

fn make_extract(from: Option<&Path>, check: bool) -> Result<(), String> {
    let packed = table::gzip(sources::faa_extract(from)?.as_bytes()).map_err(|e| e.to_string())?;
    put(&folder().join(sources::EXTRACT), &packed, check)
}

/// A gzipped text beside the database, and its bytes as they are.
fn kept(name: &str) -> Result<(String, Vec<u8>), String> {
    let packed = read(&folder().join(name))?;
    let text = table::gunzip(&packed).map_err(|e| format!("{name}: {e}"))?;
    Ok((String::from_utf8(text).map_err(|e| format!("{name}: {e}"))?, packed))
}

pub(crate) fn geoid() -> Result<Geoid, String> {
    Geoid::parse_pgm(&read(&root().join("public/assets/geoid-egm96-15.pgm"))?).map_err(|e| e.to_string())
}

fn make_ground(from: Option<&Path>, tiles: &Path, check: bool) -> Result<(), String> {
    let sources = sources::load(from, &kept(sources::EXTRACT)?.0)?;
    let (airports, rows, mut counts) = rules::candidates(&sources);
    let rows = rules::shaped(&airports, rows, &mut counts);
    let text = ground::write(&ground::survey(&rows, tiles, &geoid()?)?);
    let packed = table::gzip(text.as_bytes()).map_err(|e| e.to_string())?;
    put(&folder().join("ground.csv.gz"), &packed, check)
}

fn make_table(from: Option<&Path>, check: bool) -> Result<(), String> {
    let (extract, faa) = kept(sources::EXTRACT)?;
    let sources = sources::load(from, &extract)?;
    let (ground, packed) = kept("ground.csv.gz")?;
    let ground = ground::read(&ground)?;
    let geoid = geoid()?;
    let (airports, rows, mut counts) = rules::candidates(&sources);
    let rows = rules::shaped(&airports, rows, &mut counts);
    let rows = rules::grounded(&airports, rows, &ground, &geoid, &mut counts)?;
    let rows = rules::apart_from_each_other(&airports, rows, &mut counts);
    let table = rules::table(airports, rows, &sources, &geoid, &mut counts);
    let bytes = table.encode();
    if bytes.len() > MOST_BYTES {
        return Err(format!("the database is {} bytes, over its {MOST_BYTES}", bytes.len()));
    }
    let manifest = manifest(&table, &bytes, [&faa, &packed], &counts);
    put(&folder().join("airports.bin"), &bytes, check)?;
    put(&folder().join("manifest.json"), manifest.as_bytes(), check)
}

fn manifest(table: &Table, bytes: &[u8], [faa, ground]: [&[u8]; 2], counts: &Counts) -> String {
    let runways: Vec<_> = table.airports.iter().flat_map(|a| &a.runways).collect();
    let mut surfaces: BTreeMap<&str, u64> = BTreeMap::new();
    let mut finals = [0_u64; 4];
    for r in &runways {
        *surfaces.entry(r.surface.name()).or_default() += 1;
        for miles in r.finals {
            finals[usize::from(miles)] += 1;
        }
    }
    let with = table.airports.iter().filter(|a| !a.runways.is_empty()).count();
    let value: Value = json!({
        "design": "docs/design/m8-every-airport.md",
        "sources": sources::PINS.iter().map(|pin| json!({
            "name": pin.name, "url": pin.url, "bytes": pin.bytes, "sha256": pin.sha256,
        })).collect::<Vec<_>>(),
        "what's read of the FAA's zip": { "sha256": sha256(faa), "bytes": faa.len() },
        "ground": { "sha256": sha256(ground), "bytes": ground.len() },
        "airports.bin": { "sha256": sha256(bytes), "bytes": bytes.len() },
        "runways": runways.len(),
        "airports": with,
        "large or medium airports with no usable runway": table.airports.len() - with,
        "surfaces": surfaces,
        "ends by miles of clear final": finals,
        "runways with neither final clear": runways.iter().filter(|r| r.finals == [0, 0]).count(),
        "runways on ground raised by the geoid": runways.iter().filter(|r| r.raised).count(),
        "counts": counts,
    });
    serde_json::to_string_pretty(&value).expect("a manifest is JSON") + "\n"
}

/// The committed database.
fn bundled() -> Result<Table, String> {
    Table::decode(&read(&folder().join("airports.bin"))?).map_err(|e| e.to_string())
}

fn dump(runways: Option<&PathBuf>, airports: Option<&PathBuf>) -> Result<(), String> {
    let table = bundled()?;
    let (mut strips, mut places) = (Vec::new(), Vec::new());
    for a in &table.airports {
        let kind = match a.kind {
            Kind::Large => 0,
            Kind::Medium => 1,
            Kind::Small => 2,
        };
        let mut line = [&a.ident, &a.icao, &a.iata, &a.gps, &a.local, &a.name, &a.city, &a.country]
            .map(String::as_str)
            .join("\t");
        let elevation = a.elevation.map_or(String::new(), |e| e.to_string());
        write!(line, "\t{kind}\t{}\t{}\t{elevation}\t{}", a.at[0], a.at[1], a.beacon).expect("a string");
        places.push(line);
        for r in &a.runways {
            let marks =
                u8::from(r.estimated_heights) | u8::from(r.estimated_width) << 1 | u8::from(r.raised) << 2;
            let numbers = [
                r.ends[0][0],
                r.ends[0][1],
                r.ends[1][0],
                r.ends[1][1],
                r.heights[0],
                r.heights[1],
                r.width.into(),
                r.displaced[0].into(),
                r.displaced[1].into(),
            ]
            .map(|n| n.to_string())
            .join("\t");
            strips.push(format!(
                "{}\t{}\t{numbers}\t{}\t{}\t{marks}\t{}\t{}\t{}\t{}",
                a.ident,
                r.ids.join("/"),
                r.surface.name(),
                r.edge,
                r.finals[0],
                r.finals[1],
                r.fixtures[0],
                r.fixtures[1],
            ));
        }
    }
    for (path, lines) in [(runways, strips), (airports, places)] {
        if let Some(path) = path {
            fs::write(path, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}
