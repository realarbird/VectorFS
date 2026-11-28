//! Offline-only geometry measurement over an already cached airport region. Never downloads tiles.
//! `measure_region KBOS far` measures the region with its far sea (`around_with_far_sea`), its z10
//! tiles meshed by `build_far_sea` round the near tiles.
use std::{
    collections::BTreeSet,
    error::Error,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use vfs_scenery::{build_buildings, build_far_sea};
use vfs_world::{
    SurfaceSnapshot,
    airports::find_airport,
    geoid::Geoid,
    stream::ancestor,
    tiles::{TILE_SIZE, TerrainTile, TileKey},
    vector::{CacheLimits, VectorConfig, VectorRegion, VectorStream},
};
fn main() -> Result<(), Box<dyn Error>> {
    let icao = std::env::args().nth(1).unwrap_or_else(|| "KBOS".into());
    let airport = find_airport(&icao).ok_or("unknown airport")?;
    let root = PathBuf::from(std::env::var_os("VFS_CACHE").ok_or("set VFS_CACHE")?);
    let centre = TileKey::at(airport.lat, airport.lon, 14)?;
    let far = std::env::args().nth(2).as_deref() == Some("far");
    let region = if far { VectorRegion::around_with_far_sea(centre)? } else { VectorRegion::around(centre)? };
    let near: BTreeSet<TileKey> = region.keys().iter().copied().filter(|k| k.z == 14).collect();
    let geoid = Arc::new(Geoid::parse_pgm(&std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../public/assets/geoid-egm96-15.pgm"
    ))?)?);
    let mut cached = SurfaceSnapshot::new(Arc::clone(&geoid));
    let mut keys = BTreeSet::new();
    for key in &near {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let y = i64::from(key.y) + dy;
                if !(0..16384).contains(&y) {
                    continue;
                }
                let target =
                    TileKey { z: 14, x: (i64::from(key.x) + dx).rem_euclid(16384) as u32, y: y as u32 };
                for z in 0..=14 {
                    keys.insert(ancestor(target, z));
                }
            }
        }
    }
    let mut rasters = 0;
    for key in keys {
        let path =
            root.join("terrarium").join(key.z.to_string()).join(key.x.to_string()).join(key.y.to_string());
        if let Ok(bytes) = std::fs::read(path) {
            cached.insert_tile(Arc::new(TerrainTile::from_png(key, &bytes)?))?;
            rasters += 1;
        }
    }
    cached.set_runways(&airport.runways)?;
    let mut controlled = SurfaceSnapshot::new(geoid);
    controlled.insert_tile(Arc::new(TerrainTile::from_heights(
        TileKey { z: 0, x: 0, y: 0 },
        vec![100.0; TILE_SIZE * TILE_SIZE],
    )?))?;
    controlled.set_runways(&airport.runways)?;
    eprintln!(
        "{icao}: {} vector tiles, {rasters} cached DEM rasters; controlled placement uses a100m MSL root plus runway patches",
        region.keys().len()
    );
    let mut stream = VectorStream::new(VectorConfig::Public {
        cache_directory: root,
        region: region.clone(),
        offline: true,
        limits: CacheLimits::default(),
    })?;
    stream.want(region.keys().iter().map(|&k| (k, 0.0)));
    let mut seen = BTreeSet::new();
    let mut totals = [(0_usize, 0_usize, 0_usize, 0_usize, 0_usize, 0_usize); 2];
    let start = Instant::now();
    println!(
        "surface,z,x,y,generation,hash,parts,triangles,vertices,index_bytes,gpu_bytes,invalid,limited,missing_surface,build_us,content"
    );
    while seen.len() < region.keys().len() {
        for arrival in stream.poll() {
            let tile = arrival.result?;
            if !seen.insert(tile.key) {
                continue;
            }
            for (index, (label, surface)) in
                [("cached", &cached), ("controlled", &controlled)].into_iter().enumerate()
            {
                let mesh = if tile.key.z == 14 {
                    build_buildings(&tile, surface)?
                } else {
                    build_far_sea(&tile, surface, &near)?
                };
                // What the build made, so two builds with one toolchain can be shown to make the
                // same scenery (std's hasher is fixed within a Rust release, not across them).
                let content = {
                    let mut h = std::hash::DefaultHasher::new();
                    bytemuck::cast_slice::<_, u8>(&mesh.vertices).hash(&mut h);
                    mesh.indices.as_bytes().hash(&mut h);
                    bytemuck::cast_slice::<_, u8>(&mesh.lamps).hash(&mut h);
                    bytemuck::cast_slice::<_, u8>(&mesh.trees).hash(&mut h);
                    bytemuck::cast_slice::<_, u8>(&mesh.roads).hash(&mut h);
                    format!(
                        "{:?}{:?}{:?}{:?}",
                        mesh.stats, mesh.lamp_stats, mesh.tree_stats, mesh.road_stats
                    )
                    .hash(&mut h);
                    h.finish()
                };
                println!(
                    "{label},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{content:016x}",
                    tile.key.z,
                    tile.key.x,
                    tile.key.y,
                    tile.generation,
                    tile.content_hash,
                    mesh.parts.len(),
                    mesh.triangles(),
                    mesh.vertices.len(),
                    mesh.indices.as_bytes().len(),
                    mesh.gpu_bytes(),
                    mesh.stats.invalid,
                    mesh.stats.limited,
                    mesh.stats.missing_surface,
                    mesh.build_micros
                );
                let t = &mut totals[index];
                t.0 += mesh.gpu_bytes();
                t.1 += mesh.triangles();
                t.2 += mesh.parts.len();
                t.3 += mesh.stats.invalid;
                t.4 += mesh.stats.limited;
                t.5 += mesh.stats.missing_surface;
            }
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err(format!(
                "offline cache incomplete: {}/{}; {:?}",
                seen.len(),
                region.keys().len(),
                stream.status()
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    stream.shutdown();
    for (label, t) in ["cached", "controlled"].into_iter().zip(totals) {
        eprintln!(
            "TOTAL {label}: {} bytes ({:.3} MiB), {} triangles, {} parts, {} invalid, {} limited, {} missing_surface",
            t.0,
            t.0 as f64 / 1048576.0,
            t.1,
            t.2,
            t.3,
            t.4,
            t.5
        );
    }
    Ok(())
}
