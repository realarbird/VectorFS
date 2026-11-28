use flate2::read::GzDecoder;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};
use vfs_core::{
    math::{norm, sub},
    types::*,
};
use vfs_world::{
    airports::find_airport,
    geoid::Geoid,
    surface::{HeldSurface, SurfaceSnapshot, WorldTerrain},
    tiles::{TerrainTile, TileKey},
};
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_owned()
}
fn number(v: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(v.as_str().expect("hex"), 16).expect("bits"))
}
fn geoid() -> Arc<Geoid> {
    Arc::new(
        Geoid::parse_pgm(
            &fs::read(root().join("../../public/assets/geoid-egm96-15.pgm")).expect("geoid file"),
        )
        .expect("EGM96 grid"),
    )
}
fn manifest() -> Value {
    serde_json::from_slice(&fs::read(root().join("tests/fixtures/manifest.json")).expect("manifest"))
        .expect("JSON")
}
fn surface(icao: &str, mode: &str) -> SurfaceSnapshot {
    let mut out = SurfaceSnapshot::new(geoid());
    let airport = find_airport(icao).expect("airport");
    for runway in &airport.runways {
        out.patch_runway(runway).expect("patch");
    }
    let m = manifest();
    let region =
        m["regions"].as_array().expect("regions").iter().find(|r| r["icao"] == icao).expect("region");
    for key in region["keys"].as_array().expect("keys") {
        let name = key.as_str().expect("key");
        let parts: Vec<u32> = name.split('/').map(|x| x.parse().expect("tile number")).collect();
        if mode == "missing" || mode == "parent" && parts[0] >= 12 {
            continue;
        }
        let key = TileKey::new(parts[0] as u8, parts[1], parts[2]).expect("tile key");
        let bytes = fs::read(root().join(format!("tests/fixtures/tiles/{name}.png"))).expect("tile");
        out.insert_tile(Arc::new(TerrainTile::from_png(key, &bytes).expect("decode"))).expect("publish tile");
    }
    out
}
fn rows(icao: &str) -> Vec<Value> {
    let mut text = String::new();
    let path = root().join(format!("../vfs-sim/tests/golden/cases/{}-terrain.jsonl.gz", icao.to_lowercase()));
    GzDecoder::new(fs::File::open(path).expect("golden archive")).read_to_string(&mut text).expect("gzip");
    text.lines().map(|s| serde_json::from_str(s).expect("row")).collect()
}
fn compare(icao: &str) {
    let tol: Value = serde_json::from_slice(
        &fs::read(root().join("../vfs-sim/tests/golden/tolerances.json")).expect("frozen tolerance"),
    )
    .expect("JSON");
    let height = tol["terrain"]["height"].as_f64().expect("height tolerance");
    let normal = tol["terrain"]["normalNorm"].as_f64().expect("normal tolerance");
    let rows = rows(icao);
    let mut count = 0;
    for mode in ["resident", "parent", "missing"] {
        let mut surface = surface(icao, mode);
        for (i, row) in rows.iter().filter(|r| r["kind"] == "terrain" && r["mode"] == mode).enumerate() {
            let lat = number(&row["lat"]);
            let lon = number(&row["lon"]);
            let id = format!("{icao} {mode} #{i}");
            assert_eq!(surface.ready(lat, lon), row["ready"].as_bool().expect("readiness"), "{id} ready");
            assert!((surface.geoid(lat, lon) - number(&row["geoid"])).abs() <= height, "{id} geoid");
            let got = surface.sample(lat, lon);
            let want = &row["sample"];
            for (key, actual) in [("heightEllipsoid", got.height_ellipsoid), ("heightMsl", got.height_msl)] {
                let expected = number(&want[key]);
                assert!(
                    (actual - expected).abs() <= height,
                    "{id} {key}: {actual:.17e} vs {expected:.17e} delta{}",
                    actual - expected
                );
            }
            let expected = std::array::from_fn(|i| number(&want["normal"][i]));
            assert!(
                norm(sub(got.normal, expected)) <= normal,
                "{id} normal {:?} vs {expected:?}; delta{}",
                got.normal,
                norm(sub(got.normal, expected))
            );
            assert_eq!(got.friction.to_bits(), number(&want["friction"]).to_bits(), "{id} friction");
            assert_eq!(serde_json::to_value(got.surface).expect("surface"), want["surface"], "{id} surface");
            assert_eq!(serde_json::to_value(got.quality).expect("quality"), want["quality"], "{id} quality");
            assert_eq!(got.tile_key, want["tileKey"].as_str().expect("tile key"), "{id} tile key");
            assert_eq!(got.patch_hash, want["patchHash"].as_str().expect("patch hash"), "{id} patch hash");
            // The source's query-history fallback becomes an explicit immutable input.
            // Updating it here reproduces the original caller sequence without mutation in sample().
            if let Some(height_msl) = surface.resolved_msl(lat, lon, 14) {
                surface
                    .set_fallback(Some(HeldSurface { height_msl, tile_key: got.tile_key }))
                    .expect("held input");
            }
            count += 1;
        }
    }
    assert_eq!(count, 24);
    println!("{icao}: all24 resident/parent/missing surface cases match frozen source");
}
/// The scenery's height-only sample gives exactly the heights and quality the full sample does,
/// over the frozen cases (resident, parent and missing tiles, runway patches and the held
/// fallback) and a grid across each airport's runways and beyond.
#[test]
fn height_only_samples_match_the_full_sample() {
    let mut count = 0;
    let mut seen = Vec::new();
    for icao in ["KJAC", "KBOS"] {
        let rows = rows(icao);
        let airport = find_airport(icao).expect("airport");
        for mode in ["resident", "parent", "missing"] {
            let mut surface = surface(icao, mode);
            let mut check = |surface: &SurfaceSnapshot, lat: f64, lon: f64| {
                let (full, height) = (surface.sample(lat, lon), surface.sample_height(lat, lon));
                assert_eq!(
                    height.height_ellipsoid.to_bits(),
                    full.height_ellipsoid.to_bits(),
                    "{icao} {mode}"
                );
                assert_eq!(height.height_msl.to_bits(), full.height_msl.to_bits(), "{icao} {mode}");
                assert_eq!(height.quality, full.quality, "{icao} {mode}");
                if !seen.contains(&height.quality) {
                    seen.push(height.quality);
                }
                count += 1;
            };
            for row in rows.iter().filter(|r| r["kind"] == "terrain" && r["mode"] == mode) {
                let (lat, lon) = (number(&row["lat"]), number(&row["lon"]));
                check(&surface, lat, lon);
                if let Some(height_msl) = surface.resolved_msl(lat, lon, 14) {
                    let tile_key = surface.sample(lat, lon).tile_key;
                    surface.set_fallback(Some(HeldSurface { height_msl, tile_key })).expect("held input");
                }
            }
            for runway in &airport.runways {
                for i in -12..=12 {
                    for j in -12..=12 {
                        // Steps of about 130 m and 1.3 km (the runways' ends are in radians).
                        for step in [2e-5, 2e-4] {
                            let (i, j) = (f64::from(i) * step, f64::from(j) * step);
                            check(&surface, runway.lat + i, runway.lon + j);
                        }
                    }
                }
            }
        }
    }
    assert!(count > 5000, "{count}");
    assert_eq!(seen.len(), 4, "every quality met: {seen:?}");
}
#[test]
fn kjac_surface_matches_frozen_source() {
    compare("KJAC");
}
#[test]
fn kbos_surface_matches_frozen_source() {
    compare("KBOS");
}
#[test]
fn every_png_and_decoded_height_hash_matches_frozen_manifest() {
    let m = manifest();
    let mut count = 0;
    for row in m["tiles"].as_array().expect("tiles") {
        let key = TileKey::new(
            row["z"].as_u64().expect("z") as u8,
            row["x"].as_u64().expect("x") as u32,
            row["y"].as_u64().expect("y") as u32,
        )
        .expect("key");
        let bytes =
            fs::read(root().join("tests/fixtures").join(row["file"].as_str().expect("file"))).expect("PNG");
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), row["pngSha256"].as_str().expect("PNG SHA"));
        let tile = TerrainTile::from_png(key, &bytes).expect("tile");
        assert_eq!(tile.content_hash(), row["decodedF32Sha256"].as_str().expect("decoded hash"));
        let raw: Vec<u8> = tile.heights().iter().flat_map(|v| v.to_bits().to_le_bytes()).collect();
        assert_eq!(
            format!("{:x}", Sha256::digest(&raw)),
            row["decodedF32Sha256"].as_str().expect("decoded SHA"),
            "{}",
            key.name()
        );
        count += 1;
    }
    assert_eq!(count, 104);
}
#[test]
fn sampling_has_no_query_history_and_pinned_publications_do_not_change() {
    let a = surface("KJAC", "resident");
    let runway = find_airport("KJAC").expect("airport").runways[0].clone();
    let published = WorldTerrain::new(a);
    let old = published.snapshot();
    let before = old.sample(runway.lat, runway.lon);
    let off = (runway.lat + 0.1, runway.lon + 0.1);
    let first = old.sample(off.0, off.1);
    old.sample(runway.lat, runway.lon);
    let second = old.sample(off.0, off.1);
    assert_eq!(first, second, "sample order cannot alter fallback");
    let mut next = SurfaceSnapshot::new(geoid());
    let mut changed = runway.clone();
    changed.elevation += 10.0;
    changed.end_elevation += 10.0;
    next.patch_runway(&changed).expect("changed patch");
    published.publish(next);
    assert_eq!(old.sample(runway.lat, runway.lon), before, "old reader pins complete old publication");
    assert!((published.snapshot().sample(runway.lat, runway.lon).height_msl - before.height_msl).abs() > 9.0);
}
#[test]
fn grid_vertex_samples_share_the_contact_surface() {
    let surface = surface("KJAC", "resident");
    let runway = find_airport("KJAC").expect("airport").runways[1].clone();
    let key = TileKey::at(runway.lat, runway.lon, 14).expect("key");
    let grid = surface.height_grid(key, 33).expect("grid");
    let n = f64::from(1_u32 << key.z);
    let mut maximum = 0.0_f64;
    for j in 0..33 {
        let lat = vfs_world::tiles::inverse_mercator_v((f64::from(key.y) + j as f64 / 32.0) / n);
        for i in 0..33 {
            let lon = ((f64::from(key.x) + i as f64 / 32.0) / n) * 2.0 * std::f64::consts::PI
                - std::f64::consts::PI;
            maximum =
                maximum.max((f64::from(grid[j * 33 + i]) - surface.sample(lat, lon).height_ellipsoid).abs());
        }
    }
    assert!(maximum <= 0.05, "maximum grid vertex error {maximum}");
    assert!(surface.height_grid(key, 1).is_err());
}

#[test]
fn replay_identity_covers_neighbor_rasters_and_requires_complete_finest_coverage() {
    let complete = surface("KJAC", "resident");
    let runway = find_airport("KJAC").expect("airport").runways[1].clone();
    let first = complete.replay_identity(runway.lat, runway.lon).expect("complete identity");
    let centre = TileKey::at(runway.lat, runway.lon, 14).expect("key");
    let neighbor = TileKey::new(14, centre.x + 1, centre.y).expect("neighbor");
    let mut changed = complete.clone();
    let old = changed.tiles()[&neighbor].clone();
    let mut heights = old.heights().to_vec();
    heights[0] += 1.0;
    changed
        .insert_tile(Arc::new(TerrainTile::from_heights(neighbor, heights).expect("changed raster")))
        .expect("insert");
    assert_ne!(
        changed.replay_identity(runway.lat, runway.lon).expect("changed identity"),
        first,
        "neighbor content belongs to compatibility, even under the same tile key"
    );
    changed.remove_tile(neighbor);
    assert!(
        changed.replay_identity(runway.lat, runway.lon).is_none(),
        "partial interpolation neighborhood cannot claim exact replay"
    );
    assert!(surface("KJAC", "parent").replay_identity(runway.lat, runway.lon).is_none());
}
#[test]
fn malformed_grids_and_tiles_are_rejected_before_publication() {
    assert!(Geoid::parse_pgm(b"P5\n1440 721\n65535\n").is_err());
    assert!(Geoid::parse_pgm(b"P6\n").is_err());
    let key = TileKey::new(14, 1, 1).expect("key");
    assert!(TerrainTile::from_png(key, b"not PNG").is_err());
    assert!(TerrainTile::from_heights(key, vec![0.0; 10]).is_err());
    assert!(TerrainTile::from_heights(key, vec![f32::NAN; 256 * 256]).is_err());
    assert!(TileKey::at(f64::NAN, 0.0, 14).is_err());
    assert!(TileKey::at(0.0, 0.0, 255).is_err());
}
