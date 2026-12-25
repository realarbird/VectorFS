//! `cargo xtask stations`: the radio station database (docs/design/m8-radio-navigation.md), made
//! from pinned files and from the airport database it's laid off against.
//! - `stations [--from DIR] [--check]` writes `stations.bin` and its manifest, or with `--check`
//!   compares them with the ones there. OurAirports' file is taken from `DIR`, or else fetched;
//!   the FAA's aren't needed, only what's kept of them.
//! - `stations faa [--from DIR] [--check]` does the same for `faa.csv.gz`, what the rules read of
//!   the FAA's zips.
//! - `stations dump --out FILE` writes what `stations.bin` holds in the form
//!   `scripts/stations/reference.py` writes its own answer.

mod rules;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vfs_world::catalogue::table::{Table as Airports, gunzip, gzip};
use vfs_world::stations::table::{Spot, Table};

use crate::airports::sources::{self as shared, Csv, Pin, part, pinned};
use crate::airports::{put, read};
use crate::package::sha256;
use crate::root;
use rules::Sources;

/// The most the database may add to the app.
const MOST_BYTES: usize = 400 << 10;
const EXTRACT: &str = "faa.csv.gz";

/// Part A's commit of OurAirports, and the FAA's cycle of the same day.
const PINS: [Pin; 3] = [
    Pin {
        name: "navaids.csv",
        url: "https://raw.githubusercontent.com/davidmegginson/ourairports-data/43299cf4f504f743eca25bf0ba21758eea37ff1c/navaids.csv",
        bytes: 1_524_931,
        sha256: "d7292380662c33a95214945023ec0a5b13189599305fd18be739e167a97a9bd1",
    },
    Pin {
        name: "24_Dec_2026_ILS_CSV.zip",
        url: "https://nfdc.faa.gov/webContent/28DaySub/extra/24_Dec_2026_ILS_CSV.zip",
        bytes: 741_771,
        sha256: "279a71479f9cba2f4fbf70dec1a70bc60b02d331ef19a122a6b2b981e8b6658c",
    },
    Pin {
        name: "24_Dec_2026_NAV_CSV.zip",
        url: "https://nfdc.faa.gov/webContent/28DaySub/extra/24_Dec_2026_NAV_CSV.zip",
        bytes: 660_995,
        sha256: "5497c81875e341db10b7eb611ecfe0398f299393917f2b9afb326e90ac92c842",
    },
];

/// The files in the FAA's zips that the rules read, by pin, and the columns they read.
const FAA_READ: [(usize, &str, &[&str]); 5] = [
    (
        1,
        "ILS_BASE.csv",
        &[
            "SITE_NO",
            "RWY_END_ID",
            "ILS_LOC_ID",
            "SYSTEM_TYPE_CODE",
            "CATEGORY",
            "APCH_BEAR",
            "MAG_VAR",
            "MAG_VAR_HEMIS",
            "COMPONENT_STATUS",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "SITE_ELEVATION",
            "LOC_FREQ",
            "BK_COURSE_STATUS_CODE",
        ],
    ),
    (
        1,
        "ILS_GS.csv",
        &[
            "SITE_NO",
            "RWY_END_ID",
            "ILS_LOC_ID",
            "COMPONENT_STATUS",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "SITE_ELEVATION",
            "G_S_ANGLE",
        ],
    ),
    (
        1,
        "ILS_DME.csv",
        &[
            "SITE_NO",
            "RWY_END_ID",
            "ILS_LOC_ID",
            "COMPONENT_STATUS",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "SITE_ELEVATION",
            "CHANNEL",
        ],
    ),
    (
        1,
        "ILS_MKR.csv",
        &[
            "SITE_NO",
            "RWY_END_ID",
            "ILS_LOC_ID",
            "ILS_COMP_TYPE_CODE",
            "COMPONENT_STATUS",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "SITE_ELEVATION",
        ],
    ),
    (
        2,
        "NAV_BASE.csv",
        &[
            "NAV_ID",
            "NAV_TYPE",
            "NAME",
            "COUNTRY_CODE",
            "NAV_STATUS",
            "LAT_DECIMAL",
            "LONG_DECIMAL",
            "ELEV",
            "MAG_VARN",
            "MAG_VARN_HEMIS",
            "FREQ",
            "CHAN",
            "ALT_CODE",
            "DME_SSV",
            "TACAN_DME_LAT_DECIMAL",
            "TACAN_DME_LONG_DECIMAL",
        ],
    ),
];

fn folder() -> PathBuf {
    root().join("crates/vfs-world/data/stations")
}

fn airports() -> PathBuf {
    root().join("crates/vfs-world/data/airports")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut what, mut check) = ("table", false);
    let (mut from, mut out) = (None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut path = || rest.next().map(PathBuf::from).ok_or_else(|| format!("{arg} needs a path"));
        match arg.as_str() {
            "faa" | "dump" => what = arg,
            "--check" => check = true,
            "--from" => from = Some(path()?),
            "--out" => out = Some(path()?),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    match what {
        "faa" => make_extract(from.as_deref(), check),
        "dump" => dump(&out.ok_or("dump needs --out FILE")?),
        _ => make_table(from.as_deref(), check),
    }
}

fn make_extract(from: Option<&Path>, check: bool) -> Result<(), String> {
    let network = vfs_world::seed::Network::default();
    let zips = [pinned(&PINS[1], from, &network)?, pinned(&PINS[2], from, &network)?];
    let mut text = String::new();
    for (pin, name, columns) in FAA_READ {
        shared::extract(&zips[pin - 1], name, columns, |_| true, &mut text)?;
    }
    put(&folder().join(EXTRACT), &gzip(text.as_bytes()).map_err(|e| e.to_string())?, check)
}

/// A gzipped extract's text, and its bytes as they are.
fn kept(path: &Path) -> Result<(String, Vec<u8>), String> {
    let packed = read(path)?;
    let text = gunzip(&packed).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((String::from_utf8(text).map_err(|e| format!("{}: {e}", path.display()))?, packed))
}

fn make_table(from: Option<&Path>, check: bool) -> Result<(), String> {
    let (extract, packed) = kept(&folder().join(EXTRACT))?;
    let (surveys, _) = kept(&airports().join(shared::EXTRACT))?;
    let navaids = pinned(&PINS[0], from, &vfs_world::seed::Network::default())?;
    let navaids = String::from_utf8(navaids).map_err(|e| format!("navaids.csv: {e}"))?;
    let faa = |name: &str| Csv::parse(part(&extract, name)?);
    let survey = |name: &str| Csv::parse(part(&surveys, name)?);
    let sources = Sources {
        navaids: Csv::parse(&navaids)?,
        faa: faa("NAV_BASE.csv")?,
        localizers: faa("ILS_BASE.csv")?,
        slopes: faa("ILS_GS.csv")?,
        dmes: faa("ILS_DME.csv")?,
        markers: faa("ILS_MKR.csv")?,
        sites: survey("APT_BASE.csv")?,
        ends: survey("APT_RWY_END.csv")?,
    };
    let laid_off = read(&airports().join("airports.bin"))?;
    let known = Airports::decode(&laid_off).map_err(|e| e.to_string())?;
    let (table, counts) = rules::table(&sources, &known)?;
    let bytes = table.encode();
    if bytes.len() > MOST_BYTES {
        return Err(format!("the database is {} bytes, over its {MOST_BYTES}", bytes.len()));
    }
    let value: Value = json!({
        "design": "docs/design/m8-radio-navigation.md",
        "sources": PINS.iter().map(|pin| json!({
            "name": pin.name, "url": pin.url, "bytes": pin.bytes, "sha256": pin.sha256,
        })).collect::<Vec<_>>(),
        "what's read of the FAA's zips": { "sha256": sha256(&packed), "bytes": packed.len() },
        "airports.bin it's laid off against": { "sha256": sha256(&laid_off) },
        "stations.bin": { "sha256": sha256(&bytes), "bytes": bytes.len() },
        "stations": table.stations.len(),
        "localizers": table.landing.len(),
        "counts": counts,
    });
    let manifest = serde_json::to_string_pretty(&value).expect("a manifest is JSON") + "\n";
    put(&folder().join("stations.bin"), &bytes, check)?;
    put(&folder().join("manifest.json"), manifest.as_bytes(), check)
}

/// The committed database, a line for each thing in it.
fn dump(out: &Path) -> Result<(), String> {
    let table = Table::decode(&read(&folder().join("stations.bin"))?).map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    let or_none = |v: Option<String>| v.unwrap_or_default();
    for s in &table.stations {
        let mut line = format!(
            "S\t{}\t{}\t{}\t{}\t{}",
            if s.faa { "F" } else { "O" },
            s.ident,
            s.name,
            s.country,
            s.kind.name()
        );
        let dme = s.dme;
        let dme_at = dme.map_or(s.at, |d| d.at);
        write!(
            line,
            "\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            s.at[0],
            s.at[1],
            or_none(s.elevation.map(|e| e.to_string())),
            s.khz,
            s.vor.map_or("", |v| v.code()),
            dme.map_or("", |d| d.volume.code()),
            or_none(dme.map(|d| d.khz.to_string())),
            dme_at[0],
            dme_at[1],
            or_none(s.variation.map(|v| v.to_string())),
            u8::from(s.estimated),
        )
        .expect("a string");
        lines.push(line);
    }
    let spot = |s: Spot| format!("{}\t{}\t{}", s.along, s.across, s.elevation);
    for l in &table.landing {
        let at = format!("{}\t{}", l.airport, l.end);
        let kind = l.kind.name();
        // The FAA's own name for it, which leaves out the I that a localizer sends.
        let id = if kind == "SDF" { &l.call } else { l.call.strip_prefix('I').unwrap_or(&l.call) };
        lines.push(format!(
            "L\t{at}\t{}\t{kind}\t{}\t{}\t{}\t{}\t{}",
            l.call,
            l.category,
            l.khz,
            l.turned,
            spot(l.localizer),
            u8::from(l.back)
        ));
        if let Some((slope, angle)) = l.slope {
            lines.push(format!("G\t{at}\t{id}\t{angle}\t{}", spot(slope)));
        }
        if let Some(dme) = l.dme {
            lines.push(format!("D\t{at}\t{id}\t\t{}", spot(dme)));
        }
        for (marker, place) in &l.markers {
            lines.push(format!("M\t{at}\t{id}\t{}\t{}", marker.code(), spot(*place)));
        }
    }
    lines.sort_unstable();
    fs::write(out, lines.join("\n") + "\n").map_err(|e| format!("{}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// Its manifest names the files it's made from and laid off against as they are.
    #[test]
    fn the_committed_database_is_the_one_its_manifest_names() {
        let manifest: BTreeMap<String, Value> =
            serde_json::from_slice(&read(&folder().join("manifest.json")).unwrap()).unwrap();
        for (path, name) in [
            (folder().join("stations.bin"), "stations.bin"),
            (folder().join(EXTRACT), "what's read of the FAA's zips"),
            (airports().join("airports.bin"), "airports.bin it's laid off against"),
        ] {
            assert_eq!(manifest[name]["sha256"], sha256(&read(&path).unwrap()), "{name}");
        }
    }
}
