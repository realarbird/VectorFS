//! Deterministic, offline conversion of a bounded OSM way extract into airport pavement data.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key].as_str().filter(|s| !s.is_empty() && s.len() <= 1024).with_context(|| format!("missing {key}"))
}
fn number(value: &Value, key: &str) -> Result<f64> {
    value[key].as_f64().filter(|n| n.is_finite()).with_context(|| format!("invalid {key}"))
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn material(name: &str) -> Result<()> {
    ensure!(["asphalt", "concrete"].contains(&name), "unsupported pavement surface {name}");
    Ok(())
}
fn coordinates(value: &Value, total: &mut usize) -> Result<Vec<[f64; 2]>> {
    let geometry = value.as_array().context("complete geometry missing")?;
    ensure!((2..=8192).contains(&geometry.len()), "invalid geometry length");
    *total += geometry.len();
    ensure!(*total <= 65536, "pavement coordinate limit");
    let mut out = Vec::new();
    for point in geometry {
        let (lat, lon) = (number(point, "lat")?, number(point, "lon")?);
        ensure!(lat.abs() <= 85.0 && lon.abs() <= 180.0, "invalid coordinate");
        out.push([lat, lon]);
    }
    ensure!(out.windows(2).any(|p| p[0] != p[1]), "degenerate geometry");
    Ok(out)
}
fn closed(points: &[[f64; 2]]) -> bool {
    points.len() >= 4 && points.first() == points.last()
}
/// Inputs are local JSON bytes; no network client or clock participates in the output.
pub fn bake(source: &[u8], config: &[u8]) -> Result<Vec<u8>> {
    ensure!(source.len() <= 8 * 1024 * 1024 && config.len() <= 64 * 1024, "pavement input too large");
    let input: Value = serde_json::from_slice(source)?;
    let config_value: Value = serde_json::from_slice(config)?;
    let allowed = [
        "airport",
        "origin",
        "reference_runway",
        "default_width_m",
        "width_reason",
        "default_surface",
        "surface_reason",
        "way_overrides",
    ];
    ensure!(
        config_value.as_object().is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str()))),
        "unknown config field"
    );
    let airport = text(&config_value, "airport")?;
    ensure!(airport.len() == 4 && airport.bytes().all(|b| b.is_ascii_uppercase()), "invalid airport code");
    let reference = text(&config_value, "reference_runway")?;
    let origin = config_value["origin"].as_array().context("origin must be [latitude, longitude]")?;
    ensure!(origin.len() == 2, "origin must have two numbers");
    for (i, limit) in [85.0, 180.0].into_iter().enumerate() {
        ensure!(origin[i].as_f64().is_some_and(|n| n.is_finite() && n.abs() <= limit), "invalid origin");
    }
    let default_width = number(&config_value, "default_width_m")?;
    ensure!(default_width > 0.0 && default_width <= 100.0, "width must be in (0,100] metres");
    let width_reason = text(&config_value, "width_reason")?;
    let default_surface = text(&config_value, "default_surface")?;
    material(default_surface)?;
    let surface_reason = text(&config_value, "surface_reason")?;
    let overrides = config_value["way_overrides"].as_object().context("way_overrides must be an object")?;
    for value in overrides.values() {
        let o = value.as_object().context("override must be an object")?;
        ensure!(
            o.keys().all(|k| ["width_m", "width_reason", "surface", "surface_reason"].contains(&k.as_str()))
                && (o.contains_key("width_m") || o.contains_key("surface")),
            "unknown or empty override"
        );
    }
    let elements = input["elements"].as_array().context("OSM elements missing")?;
    ensure!(!elements.is_empty() && elements.len() <= 512, "invalid pavement feature count");
    let mut seen = BTreeSet::new();
    let mut used_overrides = BTreeSet::new();
    let mut points_total = 0;
    let mut features = Vec::new();
    for element in elements {
        let kind = text(element, "type")?;
        ensure!(["way", "relation"].contains(&kind), "unsupported OSM element");
        let id = element["id"].as_u64().filter(|n| *n > 0).context("way ID missing")?;
        ensure!(seen.insert((kind.to_owned(), id)), "duplicate source ID {id}");
        let version = element["version"].as_u64().filter(|n| *n > 0).context("way version missing")?;
        let timestamp = text(element, "timestamp")?;
        let tags = element["tags"].as_object().context("way tags missing")?;
        let aeroway = tags.get("aeroway").and_then(Value::as_str).context("aeroway tag missing")?;
        ensure!(["taxiway", "apron"].contains(&aeroway), "unsupported aeroway on way {id}");
        ensure!(
            tags.len() <= 16 && tags.values().all(|v| v.as_str().is_some_and(|s| s.len() <= 1024)),
            "invalid tags"
        );
        let (points, rings) = if kind == "way" {
            (coordinates(&element["geometry"], &mut points_total)?, Vec::new())
        } else {
            ensure!(
                aeroway == "apron" && tags.get("type").is_some_and(|v| v == "multipolygon"),
                "unsupported relation"
            );
            let members = element["members"].as_array().context("relation members missing")?;
            ensure!(!members.is_empty() && members.len() <= 64, "invalid relation members");
            let mut outer = Vec::new();
            let mut holes = Vec::new();
            for member in members {
                ensure!(member["type"] == "way" && member["ref"].as_u64().is_some(), "invalid member");
                let ring = coordinates(&member["geometry"], &mut points_total)?;
                ensure!(closed(&ring), "open member requires explicit ring assembly before this bake");
                match member["role"].as_str() {
                    Some("outer") => outer.push(ring),
                    Some("inner") => holes.push(ring),
                    _ => bail!("unsupported member role"),
                }
            }
            ensure!(outer.len() == 1, "this bake requires one outer per apron relation");
            outer.extend(holes);
            (Vec::new(), outer)
        };
        let id_string = id.to_string();
        let override_ = if kind == "way" { overrides.get(&id_string) } else { None };
        if override_.is_some() {
            used_overrides.insert(id_string);
        }
        let (surface, inferred, reason) = if let Some(o) = override_.filter(|o| o.get("surface").is_some()) {
            (text(o, "surface")?, true, text(o, "surface_reason")?)
        } else if let Some(surface) = tags.get("surface").and_then(Value::as_str) {
            (surface, false, "OSM surface tag")
        } else {
            (default_surface, true, surface_reason)
        };
        material(surface)?;
        let shape = if kind == "relation" {
            json!({"kind":"polygon", "rings":rings})
        } else if aeroway == "apron" || tags.get("area").is_some_and(|v| v == "yes") {
            ensure!(closed(&points), "area way {id} is not closed");
            json!({"kind":"polygon", "rings":[points]})
        } else {
            let (width, why) = if let Some(o) = override_.filter(|o| o.get("width_m").is_some()) {
                (number(o, "width_m")?, text(o, "width_reason")?)
            } else {
                (default_width, width_reason)
            };
            ensure!(width > 0.0 && width <= 100.0, "invalid corridor width on way {id}");
            json!({"kind":"corridor", "points":points, "width_m":width, "width_inferred":true, "width_reason":why})
        };
        features.push(json!({
            "source":{"type":kind,"id":id,"version":version,"timestamp":timestamp,"tags":tags},
            "material":{"name":surface,"inferred":inferred,"reason":reason},
            "geometry":shape
        }));
    }
    if used_overrides.len() != overrides.len() {
        bail!("override names a way not in the source extract");
    }
    features.sort_by_key(|f| {
        (f["source"]["type"].as_str().unwrap().to_owned(), f["source"]["id"].as_u64().unwrap())
    });
    let output = json!({
        "schema":1,"airport":airport,"origin":origin,"reference_runway":reference,
        "license":"ODbL-1.0","attribution":"© OpenStreetMap contributors",
        "source_sha256":hash(source),"config_sha256":hash(config),"features":features
    });
    let mut bytes = serde_json::to_vec_pretty(&output)?;
    bytes.push(b'\n');
    let definition =
        vfs_world::airports::find_airport(airport).context("airport must exist in the pinned table")?;
    vfs_world::pavement::validate(std::str::from_utf8(&bytes)?, &definition)
        .context("validate baked geometry")?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &[u8] = include_bytes!("../../../crates/vfs-world/data/pavement/KJAC/source.json");
    const CONFIG: &[u8] = include_bytes!("../../../crates/vfs-world/data/pavement/KJAC/config.json");
    #[test]
    fn kjac_bake_is_deterministic_and_retains_all_ways_and_inference() {
        let a = bake(SOURCE, CONFIG).unwrap();
        assert_eq!(a, bake(SOURCE, CONFIG).unwrap());
        assert_eq!(a, include_bytes!("../../../crates/vfs-world/data/pavement/KJAC/pavement.json"));
        let out: Value = serde_json::from_slice(&a).unwrap();
        assert_eq!(out["features"].as_array().unwrap().len(), 33);
        let corridors: Vec<_> = out["features"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["geometry"]["kind"] == "corridor")
            .collect();
        assert_eq!(corridors.len(), 31);
        assert!(
            corridors
                .iter()
                .all(|f| f["geometry"]["width_m"] == 20.0 && f["geometry"]["width_inferred"] == true)
        );
        let areas: Vec<_> = out["features"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["geometry"]["kind"] == "polygon")
            .collect();
        assert_eq!(areas.len(), 2);
        assert_eq!(areas.iter().map(|f| f["geometry"]["rings"].as_array().unwrap().len()).sum::<usize>(), 3);
        assert_eq!(
            out["features"].as_array().unwrap().iter().filter(|f| f["material"]["inferred"] == true).count(),
            31
        );
        assert_eq!(out["source_sha256"], hash(SOURCE));
        let mut changed: Value = serde_json::from_slice(CONFIG).unwrap();
        changed["way_overrides"] =
            json!({"847573416":{"width_m":18.0,"width_reason":"configured imagery check, still inferred"}});
        let b: Value =
            serde_json::from_slice(&bake(SOURCE, &serde_json::to_vec(&changed).unwrap()).unwrap()).unwrap();
        assert_ne!(out["config_sha256"], b["config_sha256"]);
        assert_eq!(
            b["features"].as_array().unwrap().iter().find(|f| f["source"]["id"] == 847573416_u64).unwrap()["geometry"]
                ["width_m"],
            18.0
        );
    }
    #[test]
    fn bad_config_or_incomplete_source_fails_instead_of_guessing() {
        let mut c: Value = serde_json::from_slice(CONFIG).unwrap();
        c["default_width_m"] = json!(-1);
        assert!(bake(SOURCE, &serde_json::to_vec(&c).unwrap()).is_err());
        let mut c: Value = serde_json::from_slice(CONFIG).unwrap();
        c["way_overrides"] = json!({"1":{"width_m":18,"width_reason":"typo"}});
        assert!(bake(SOURCE, &serde_json::to_vec(&c).unwrap()).is_err());
        let mut c: Value = serde_json::from_slice(CONFIG).unwrap();
        c["way_overrides"] = json!({"847573416":{"widht_m":18,"width_reason":"misspelled"}});
        assert!(bake(SOURCE, &serde_json::to_vec(&c).unwrap()).is_err());
        let mut broken: Value = serde_json::from_slice(SOURCE).unwrap();
        let relation =
            broken["elements"].as_array_mut().unwrap().iter_mut().find(|e| e["type"] == "relation").unwrap();
        relation["members"][0]["geometry"].as_array_mut().unwrap().pop();
        assert!(bake(&serde_json::to_vec(&broken).unwrap(), CONFIG).is_err());
        let mut s: Value = serde_json::from_slice(SOURCE).unwrap();
        s["elements"][0]["geometry"] = json!([]);
        assert!(bake(&serde_json::to_vec(&s).unwrap(), CONFIG).is_err());
    }
}
