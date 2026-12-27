//! `cargo xtask windsocks --from FILE [--check]`: the windsocks the app carries
//! (docs/design/m8-real-windsocks.md), from an Overpass server's answer to `QUERY`, saved in FILE.
//! With `--check` it compares them with the ones there. The map changes all the time, so there's no
//! answer to pin: what's kept of it is the file itself, and the manifest says when the map was read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use vfs_world::airports::{Runway, airports};
use vfs_world::catalogue::catalogue;
use vfs_world::catalogue::table::gzip;
use vfs_world::windsocks::Windsock;

use crate::airports::{put, read};
use crate::package::sha256;
use crate::root;

const QUERY: &str = "[out:json][timeout:200];node[aeroway=windsock];out;";
const LICENSE: &str = "© OpenStreetMap contributors, ODbL 1.0, https://www.openstreetmap.org/copyright";
/// The most the file may add to the app.
const MOST_BYTES: usize = 120 << 10;

fn folder() -> PathBuf {
    root().join("crates/vfs-world/data/windsocks")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut from, mut check) = (None, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--from" => from = Some(PathBuf::from(rest.next().ok_or("--from needs a path")?)),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    make(&from.ok_or_else(|| format!("windsocks needs --from FILE, the answer to {QUERY}"))?, check)
}

fn make(from: &Path, check: bool) -> Result<(), String> {
    let answer: Value =
        serde_json::from_slice(&read(from)?).map_err(|e| format!("{}: {e}", from.display()))?;
    let time = answer["osm3s"]["timestamp_osm_base"].as_str().ok_or("the answer gives no time")?;
    let (kept, counts) = choose(&answer, &runways())?;
    let mut text = format!("# {LICENSE}\n# The map at {time}. node,latitude,longitude,lit\n");
    kept.iter().for_each(|sock| text.push_str(&sock.line()));
    let bytes = gzip(text.as_bytes()).map_err(|e| e.to_string())?;
    if bytes.len() > MOST_BYTES {
        return Err(format!("the file is {} bytes, over its {MOST_BYTES}", bytes.len()));
    }
    let manifest = json!({
        "design": "docs/design/m8-real-windsocks.md",
        "license": LICENSE,
        "query": QUERY,
        "the map's time": time,
        "windsocks.csv.gz": { "sha256": sha256(&bytes), "bytes": bytes.len() },
        "windsocks": kept.len(),
        "counts": counts,
    });
    let manifest = serde_json::to_string_pretty(&manifest).expect("a manifest is JSON") + "\n";
    put(&folder().join("windsocks.csv.gz"), &bytes, check)?;
    put(&folder().join("manifest.json"), manifest.as_bytes(), check)
}

fn runways() -> Vec<Runway> {
    let all = airports().into_iter().chain(catalogue().entries().filter_map(|entry| entry.airport()));
    all.flat_map(|airport| airport.runways).collect()
}

/// The windsocks to keep, by their node, and how many were kept and left out, and why.
fn choose(
    answer: &Value,
    runways: &[Runway],
) -> Result<(Vec<Windsock>, BTreeMap<&'static str, usize>), String> {
    let (mut kept, mut counts) = (Vec::new(), BTreeMap::new());
    for node in answer["elements"].as_array().ok_or("the answer has no elements")? {
        let at = |key: &str| node[key].as_f64().map(|v| (v * 1e7).round() as i32);
        let (Some(number), Some(lat), Some(lon)) = (node["id"].as_u64(), at("lat"), at("lon")) else {
            return Err(format!("a node without a number or a place: {node}"));
        };
        let tag = |key: &str| node["tags"][key].as_str();
        let lit = match tag("lit") {
            Some("yes") => Some(true),
            Some("no") => Some(false),
            _ => None,
        };
        let sock = Windsock { node: number, at: [lat, lon], lit };
        let near = runways.iter().any(|runway| sock.is_near(runway));
        let what = if tag("tourism").is_some() {
            "left out: something for tourists"
        } else if !near {
            "left out: no runway within 1 km"
        } else {
            kept.push(sock);
            match lit {
                Some(true) => "lit",
                Some(false) => "not lit",
                None => "the map doesn't say if it's lit",
            }
        };
        *counts.entry(what).or_default() += 1;
    }
    kept.sort_by_key(|sock| sock.node);
    if kept.windows(2).any(|w| w[0].node == w[1].node) {
        return Err("the answer has a node twice".to_owned());
    }
    Ok((kept, counts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vfs_world::airports::find_airport;

    #[test]
    fn the_committed_file_is_the_one_its_manifest_names() {
        let manifest: Value =
            serde_json::from_slice(&read(&folder().join("manifest.json")).unwrap()).unwrap();
        let bytes = read(&folder().join("windsocks.csv.gz")).unwrap();
        assert_eq!(manifest["windsocks.csv.gz"]["sha256"], sha256(&bytes));
        assert_eq!(manifest["windsocks"], vfs_world::windsocks::windsocks().len());
        assert_eq!((manifest["query"].as_str(), manifest["license"].as_str()), (Some(QUERY), Some(LICENSE)));
    }

    #[test]
    fn what_is_near_a_runway_and_not_a_sculpture_is_kept() {
        let boston = find_airport("KBOS").unwrap().runways;
        let node =
            |id: u64, lat: f64, tags: Value| json!({ "id": id, "lat": lat, "lon": -71.0, "tags": tags });
        let answer = json!({ "elements": [
            node(3, 42.36, json!({ "lit": "yes" })),
            node(1, 42.36, json!({ "lit": "no" })),
            node(2, 42.36, json!({ "lit": "dusk" })),
            node(4, 42.36, json!({ "tourism": "artwork" })),
            node(5, 42.5, json!({})),
        ] });
        let (kept, counts) = choose(&answer, &boston).unwrap();
        let got: Vec<_> = kept.iter().map(|s| (s.node, s.lit)).collect();
        assert_eq!(got, [(1, Some(false)), (2, None), (3, Some(true))]);
        assert_eq!(counts.values().sum::<usize>(), 5);
        let twice = json!({ "elements": [node(1, 42.36, json!({})), node(1, 42.36, json!({}))] });
        assert!(choose(&twice, &boston).is_err());
        assert!(
            choose(&json!({ "elements": [{ "id": 1 }] }), &boston).is_err()
                && choose(&json!({}), &boston).is_err()
        );
    }
}
