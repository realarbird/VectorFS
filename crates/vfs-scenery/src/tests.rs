use super::*;
use crate::mesh::geo;
use glam::{DVec2, DVec3};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use vfs_core::{
    geodesy::{from_ecef, ned_basis, to_ecef},
    types::TerrainSampler,
};
use vfs_world::{
    SurfaceSnapshot, WorldTerrain,
    geoid::Geoid,
    tiles::{TILE_SIZE, TerrainTile, TileKey, mercator_u, mercator_v},
    vector::{Building, Geometry, Point, Polygon, VectorFeature, VectorTile, decode_tile},
};
fn key() -> TileKey {
    TileKey { z: 14, x: 4960, y: 6059 }
}
fn surface(height: f32) -> SurfaceSnapshot {
    static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
    let geoid = GEOID.get_or_init(|| {
        Arc::new(
            Geoid::parse_pgm(
                &std::fs::read(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../public/assets/geoid-egm96-15.pgm"
                ))
                .unwrap(),
            )
            .unwrap(),
        )
    });
    let mut s = SurfaceSnapshot::new(Arc::clone(geoid));
    s.insert_tile(Arc::new(
        TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![height; TILE_SIZE * TILE_SIZE])
            .unwrap(),
    ))
    .unwrap();
    s
}
fn ring(points: &[(i32, i32)]) -> Vec<Point> {
    points.iter().map(|&(x, y)| Point { x, y }).collect()
}
fn tile(exterior: Vec<Point>, holes: Vec<Vec<Point>>, height: Option<f64>) -> VectorTile {
    let mut tile = decode_tile(key(), "test", &[]).unwrap();
    tile.buildings.push(VectorFeature {
        id: Some(u64::MAX),
        ordinal: 7,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon { exterior, holes }]),
        attributes: Building { render_height: height, ..Building::default() },
    });
    tile
}
fn square() -> VectorTile {
    tile(ring(&[(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000)]), Vec::new(), Some(10.0))
}
fn world_position(mesh: &BuildingMesh, v: &BuildingVertex) -> DVec3 {
    mesh.centre + DVec3::from_array(v.position.map(f64::from))
}
fn xy(mesh: &BuildingMesh, v: DVec3) -> DVec2 {
    let ll = from_ecef(v.to_array());
    let n = f64::from(1 << mesh.key.z);
    DVec2::new(
        (mercator_u(ll.lon) * n - f64::from(mesh.key.x)) * 4096.0,
        (mercator_v(ll.lat) * n - f64::from(mesh.key.y)) * 4096.0,
    )
}
fn closed(mesh: &BuildingMesh) {
    type P = (i64, i64, i64);
    let mut edges: BTreeMap<(P, P), usize> = BTreeMap::new();
    let point = |v: &BuildingVertex| -> P {
        let p = v.position.map(|n| (f64::from(n) * 1000.0).round() as i64);
        (p[0], p[1], p[2])
    };
    for triangle in mesh.vertices.as_chunks::<3>().0 {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (point(&triangle[a]), point(&triangle[b]));
            let edge = if a < b { (a, b) } else { (b, a) };
            *edges.entry(edge).or_default() += 1;
        }
    }
    assert!(
        edges.values().all(|n| *n == 2),
        "unclosed mesh edges: {:?}",
        edges.iter().filter(|(_, n)| **n != 2).take(8).collect::<Vec<_>>()
    );
}
#[test]
fn simple_extrusion_has_closed_walls_outward_normals_and_lowest_foundation() {
    let s = surface(100.0);
    let m = build_buildings(&square(), &s).unwrap();
    assert_eq!(m.stats.buildings, 1);
    assert_eq!(m.parts.len(), 1);
    assert_eq!(m.triangles(), 12);
    assert_eq!((m.parts[0].roof_triangles, m.parts[0].floor_triangles, m.parts[0].wall_triangles), (2, 2, 8));
    assert_eq!(m.parts[0].base_msl, 100.0);
    for v in &m.vertices {
        assert!(world_position(&m, v).distance(m.bounds.0) <= m.bounds.1 + 1e-6);
    }
    closed(&m);
    let inside = m.vertices.iter().map(|v| world_position(&m, v)).sum::<DVec3>() / m.vertices.len() as f64;
    for tri in m.vertices.as_chunks::<3>().0 {
        let p = tri.map(|v| world_position(&m, &v));
        let n = DVec3::from_array(tri[0].normal.map(f64::from));
        assert!((n.length() - 1.0).abs() < 1e-5);
        assert!((p[1] - p[0]).cross(p[2] - p[0]).dot(n) > 0.0);
        assert!(((p[0] + p[1] + p[2]) / 3.0 - inside).dot(n) > 0.0, "face points into solid");
        for v in tri {
            assert!(v.position.iter().chain(v.normal.iter()).chain(v.albedo.iter()).all(|f| f.is_finite()));
            let ll = from_ecef(world_position(&m, v).to_array());
            let h = ll.altitude - s.geoid(ll.lat, ll.lon);
            assert!((h - 100.0).abs() < 0.01 || (h - 110.0).abs() < 0.01);
        }
    }
}
#[test]
fn courtyard_roofs_and_floors_leave_holes_open() {
    let t = tile(
        ring(&[(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000)]),
        vec![ring(&[(1250, 1250), (1250, 1750), (1750, 1750), (1750, 1250)])],
        Some(20.0),
    );
    let m = build_buildings(&t, &surface(0.0)).unwrap();
    assert_eq!(m.triangles(), 32);
    closed(&m);
    let part = &m.parts[0];
    assert_eq!((part.roof_triangles, part.floor_triangles, part.wall_triangles), (8, 8, 16));
    let up = m.centre.normalize();
    let mut roofs = 0;
    for tri in m.vertices.as_chunks::<3>().0 {
        let normal = DVec3::from_array(tri[0].normal.map(f64::from));
        if normal.dot(up) > 0.9 {
            roofs += 1;
            let c = tri.map(|v| world_position(&m, &v)).into_iter().sum::<DVec3>() / 3.0;
            let p = xy(&m, c);
            assert!(
                !(p.x > 1250.01 && p.x < 1749.99 && p.y > 1250.01 && p.y < 1749.99),
                "roof covers hole at {p:?}"
            );
        }
    }
    assert_eq!(roofs, 8);
}
#[test]
fn footprint_vertices_removed_for_triangulation_still_anchor_the_base() {
    let mut s = surface(100.0);
    let heights = (0..TILE_SIZE * TILE_SIZE)
        .map(|i| if (60..80).contains(&(i % TILE_SIZE)) { 50.0 } else { 100.0 })
        .collect();
    s.insert_tile(Arc::new(TerrainTile::from_heights(key(), heights).unwrap())).unwrap();
    let t = tile(
        ring(&[(256, 256), (1024, 256), (1792, 256), (1792, 1792), (256, 1792)]),
        Vec::new(),
        Some(10.0),
    );
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.parts[0].base_msl, 50.0);
    let Geometry::Polygons(polygons) = &t.buildings[0].geometry else { panic!() };
    for p in &polygons[0].exterior {
        let (lat, lon) = geo(t.key, DVec2::new(p.x.into(), p.y.into()), 4096);
        assert!(m.parts[0].base_msl <= s.sample(lat, lon).height_msl);
    }
    assert_eq!(m.triangles(), 12);
    closed(&m);
}
#[test]
fn attribute_heights_defaults_hide_and_colour_are_bounded() {
    let s = surface(0.0);
    let mut t = square();
    t.buildings[0].attributes.render_min_height = Some(4.0);
    t.buildings[0].attributes.colour = Some("#ffffff".into());
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!((m.parts[0].min_height, m.parts[0].height), (4.0, 10.0));
    assert!(m.vertices.iter().all(|v| v.albedo.iter().all(|c| *c >= 0.024 && *c <= 0.65)));
    t.buildings[0].attributes.hide_3d = Some(true);
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.stats.hidden, 1);
    assert!(m.vertices.is_empty());
    t.buildings[0].attributes.hide_3d = None;
    t.buildings[0].attributes.render_height = None;
    let m = build_buildings(&t, &s).unwrap();
    assert!(m.parts[0].height > 4.0 && m.parts[0].height <= 24.0);
    t.buildings[0].attributes.render_min_height = Some(1001.0);
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.stats.invalid, 1);
    assert!(m.vertices.is_empty());
}
#[test]
fn buffered_meshes_clip_to_their_tile_without_clamping_footprint_topology() {
    let t = tile(ring(&[(-100, 1000), (1000, 1000), (1000, 2000), (-100, 2000)]), Vec::new(), Some(10.0));
    let m = build_buildings(&t, &surface(0.0)).unwrap();
    assert!(!m.vertices.is_empty());
    for v in &m.vertices {
        let p = xy(&m, world_position(&m, v));
        assert!(p.x >= -0.01 && p.x <= 4096.01 && p.y >= -0.01 && p.y <= 4096.01, "{p:?}");
    }
}
#[test]
fn coplanar_boundary_walls_have_one_owner_across_buffered_tiles() {
    let s = surface(100.0);
    let a = tile(ring(&[(3000, 1000), (4096, 1000), (4096, 2000), (3000, 2000)]), Vec::new(), Some(10.0));
    let mut b = tile(ring(&[(-1096, 1000), (0, 1000), (0, 2000), (-1096, 2000)]), Vec::new(), Some(10.0));
    b.key.x += 1;
    let a = build_buildings(&a, &s).unwrap();
    let b = build_buildings(&b, &s).unwrap();
    assert_eq!(a.parts[0].wall_triangles, 6);
    assert_eq!(b.parts[0].wall_triangles, 2);
    assert_eq!(a.triangles() + b.triangles(), 12);
}
#[test]
fn invalid_topology_and_size_limits_skip_only_the_bad_polygon() {
    let mut t = square();
    let good = std::mem::replace(&mut t.buildings[0].geometry, Geometry::Points(Vec::new()));
    let Geometry::Polygons(mut polys) = good else { panic!() };
    polys.insert(
        0,
        Polygon { exterior: ring(&[(100, 100), (500, 500), (100, 500), (500, 100)]), holes: Vec::new() },
    );
    t.buildings[0].geometry = Geometry::Polygons(polys);
    let m = build_buildings(&t, &surface(0.0)).unwrap();
    assert_eq!(m.stats.invalid, 1);
    assert_eq!(m.stats.polygons, 1);
    let mut t = square();
    let Geometry::Polygons(p) = &mut t.buildings[0].geometry else { panic!() };
    p[0].exterior = vec![Point { x: 0, y: 0 }; MAX_POLYGON_VERTICES + 1];
    let m = build_buildings(&t, &surface(0.0)).unwrap();
    assert_eq!(m.stats.limited, 1);
    assert!(m.vertices.is_empty());
}
#[test]
fn missing_elevation_is_deferred_and_actual_raster_changes_invalidate() {
    let s = surface(100.0);
    let t = square();
    let mut missing = s.clone();
    missing.remove_tile(TileKey::new(0, 0, 0).unwrap());
    let m = build_buildings(&t, &missing).unwrap();
    assert!(m.vertices.is_empty());
    assert_eq!(m.stats.missing_surface, 1);
    assert!(m.stamp.outdated(&s));
    let m = build_buildings(&t, &s).unwrap();
    let mut finer = s.clone();
    finer
        .insert_tile(Arc::new(TerrainTile::from_heights(key(), vec![200.0; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
    assert!(m.stamp.outdated(&finer));
    let rebuilt = build_buildings(&t, &finer).unwrap();
    assert_eq!(rebuilt.parts[0].base_msl, 200.0);
    finer
        .insert_tile(Arc::new(TerrainTile::from_heights(key(), vec![300.0; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
    assert!(rebuilt.stamp.outdated(&finer));
    let mut unrelated = s.clone();
    unrelated
        .insert_tile(Arc::new(
            TerrainTile::from_heights(TileKey { z: 14, x: 10, y: 10 }, vec![200.0; TILE_SIZE * TILE_SIZE])
                .unwrap(),
        ))
        .unwrap();
    assert!(!m.stamp.outdated(&unrelated));
}
#[test]
fn a_fine_neighbour_does_not_mask_changes_to_its_bilinear_coarse_raster() {
    let mut s = surface(100.0);
    let own = vfs_world::stream::ancestor(key(), 13);
    let neighbour = TileKey { z: 13, x: own.x - 1, y: own.y };
    let fine_neighbour = TileKey { z: 14, x: key().x - 1, y: key().y };
    for (k, h) in [(own, 100.0), (neighbour, 50.0), (fine_neighbour, 900.0)] {
        s.insert_tile(Arc::new(TerrainTile::from_heights(k, vec![h; TILE_SIZE * TILE_SIZE]).unwrap()))
            .unwrap();
    }
    let t = tile(ring(&[(1, 1000), (512, 1000), (512, 1500), (1, 1500)]), Vec::new(), Some(10.0));
    let mesh = build_buildings(&t, &s).unwrap();
    s.insert_tile(Arc::new(TerrainTile::from_heights(neighbour, vec![0.0; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
    let rebuilt = build_buildings(&t, &s).unwrap();
    assert!(rebuilt.parts[0].base_msl < mesh.parts[0].base_msl - 10.0);
    assert!(mesh.stamp.outdated(&s));
}
#[test]
fn dependency_keys_wrap_x_and_omit_polar_y_rows() {
    let s = surface(100.0);
    for y in [0, (1 << 14) - 1] {
        let mut t = tile(ring(&[(1, 1), (512, 1), (512, 512), (1, 512)]), Vec::new(), Some(10.0));
        t.key = TileKey { z: 14, x: 0, y };
        let m = build_buildings(&t, &s).unwrap();
        assert_eq!(m.stats.polygons, 1);
        let mut changed = s.clone();
        changed
            .insert_tile(Arc::new(
                TerrainTile::from_heights(
                    TileKey { z: 14, x: (1 << 14) - 1, y },
                    vec![0.0; TILE_SIZE * TILE_SIZE],
                )
                .unwrap(),
            ))
            .unwrap();
        assert!(m.stamp.outdated(&changed));
        assert!(m.vertices.iter().all(|v| v.position.iter().chain(v.normal.iter()).all(|f| f.is_finite())));
    }
}
#[test]
fn kbos_fixture_mesh_counts_finite_vertices_and_anchor_measurement() {
    let bytes = include_bytes!("../../vfs-world/tests/fixtures/vector/kbos-14-4960-6059.pbf");
    let t = decode_tile(key(), "fixture", bytes).unwrap();
    let s = surface(100.0);
    let now = Instant::now();
    let m = build_buildings(&t, &s).unwrap();
    eprintln!(
        "KBOS scenery: stats={:?}, parts={}, triangles={}, vertices={}, bytes={}, wall/roof/floor={:?}, time={:?}",
        m.stats,
        m.parts.len(),
        m.triangles(),
        m.vertices.len(),
        m.bytes(),
        m.parts.iter().fold((0, 0, 0), |(w, r, f), p| (
            w + p.wall_triangles,
            r + p.roof_triangles,
            f + p.floor_triangles
        )),
        now.elapsed()
    );
    assert_eq!(m.stats.buildings, 2);
    assert_eq!(m.stats.invalid, 0);
    assert_eq!(m.stats.limited, 0);
    assert_eq!(m.stats.polygons, 188);
    assert_eq!(m.parts.len(), 188);
    assert_eq!(m.triangles(), 3657);
    assert_eq!(m.vertices.len(), 10971);
    assert_eq!(
        m.parts.iter().fold((0, 0, 0), |(w, r, f), p| (
            w + p.wall_triangles,
            r + p.roof_triangles,
            f + p.floor_triangles
        )),
        (2171, 743, 743)
    );
    for part in &m.parts {
        assert_eq!(part.base_msl, 100.0);
        assert!(part.wall_triangles > 0 && part.roof_triangles > 0);
    }
    assert!(m.vertices.iter().all(|v| v.position.iter().chain(v.normal.iter()).all(|n| n.is_finite())));
}
fn await_mesh(link: &SceneryLink, predicate: impl Fn(&BuildingMesh) -> bool) -> BuildingMesh {
    let now = Instant::now();
    loop {
        if let Some(r) = link.poll() {
            let m = r.result.unwrap();
            if predicate(&m) {
                return m;
            }
        }
        assert!(now.elapsed() < Duration::from_secs(15), "scenery worker timed out: {:?}", link.status());
        std::thread::yield_now();
    }
}
#[test]
fn worker_coalesces_demand_and_rebuilds_when_elevation_refines() {
    let s = surface(100.0);
    let world = Arc::new(WorldTerrain::new(s.clone()));
    let link = SceneryLink::new(Arc::clone(&world)).unwrap();
    let t = Arc::new(square());
    link.want([Arc::clone(&t), Arc::clone(&t)]).unwrap();
    let m = await_mesh(&link, |m| !m.vertices.is_empty());
    assert_eq!(m.parts[0].base_msl, 100.0);
    assert_eq!(link.status().wanted, 1);
    let mut finer = s;
    finer
        .insert_tile(Arc::new(TerrainTile::from_heights(key(), vec![200.0; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
    world.publish(finer);
    let m = await_mesh(&link, |m| m.parts[0].base_msl == 200.0);
    assert_eq!(m.stats.buildings, 1);
    link.want(Vec::new()).unwrap();
    assert_eq!(link.status().wanted, 0);
    link.shutdown();
}
#[test]
fn worker_rejects_mixed_generations_and_shuts_down_with_a_full_result_queue() {
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(100.0)))).unwrap();
    let original = Arc::new(square());
    link.want([Arc::clone(&original)]).unwrap();
    let mut other = square();
    other.key.x += 1;
    other.generation = "other".into();
    assert!(link.want([Arc::clone(&original), Arc::new(other)]).is_err());
    assert_eq!(link.status().wanted, 1); // validation leaves demand atomic
    await_mesh(&link, |_| true); // drain initial demand before deliberately filling the queue
    let mut many = Vec::new();
    for i in 0..4 {
        let mut t = square();
        t.key.x += i;
        many.push(Arc::new(t));
    }
    link.want(many).unwrap();
    let start = Instant::now();
    while link.status().prepared_tiles < 2 {
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    // The worker has filled its two-result channel; shutdown must not need a consumer.
    link.shutdown();
    link.shutdown();
}
#[test]
fn adding_demand_does_not_strand_an_unchanged_queued_result() {
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(100.0)))).unwrap();
    let first = Arc::new(square());
    link.want([Arc::clone(&first)]).unwrap();
    let start = Instant::now();
    while link.status().prepared_tiles != 1 {
        assert!(start.elapsed() < Duration::from_secs(15));
        std::thread::yield_now();
    }
    let mut second = square();
    second.key.x += 1;
    let second = Arc::new(second);
    link.want([Arc::clone(&first), second]).unwrap();
    let a = await_mesh(&link, |_| true);
    let b = await_mesh(&link, |_| true);
    assert_eq!([a.key, b.key], [key(), TileKey { x: key().x + 1, ..key() }]);
    link.shutdown();
}
#[test]
fn hardware_gbuffer_pass_uploads_worker_mesh_and_draws_it() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    let Ok(mut capture) = Capture::new(480, 320) else {
        return;
    };
    if capture.gpu().is_software_adapter() {
        eprintln!("Skipping scenery GPU capture on software adapter: {}", capture.adapter());
        return;
    }
    eprintln!("Scenery GPU adapter: {}", capture.adapter());
    let s = surface(100.0);
    let t = Arc::new(tile(
        ring(&[(1900, 1900), (2200, 1900), (2200, 2200), (1900, 2200)]),
        Vec::new(),
        Some(100.0),
    ));
    let world = Arc::new(WorldTerrain::new(s));
    let link = SceneryLink::new(world).unwrap();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let target = DVec3::from(to_ecef(lat, lon, 130.0));
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let eye = target + e * 250.0 - n * 250.0 + up * 160.0;
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: (target - eye).as_vec3().normalize(),
        up: up.as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up + n + e).as_vec3().normalize(),
        exposure: Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };
    let baseline = capture.frame(&inputs).unwrap();
    let layout = capture.renderer_mut().view_layout().clone();
    let pass = Buildings::new(capture.gpu(), &layout, Arc::clone(&link));
    capture.renderer_mut().add_pass(Box::new(pass));
    link.want([t]).unwrap();
    let start = Instant::now();
    let pixels = loop {
        let p = capture.frame(&inputs).unwrap();
        if link.status().gpu_tiles == 1 {
            break p;
        }
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
    };
    let different = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(baseline.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(a, b)| a.abs_diff(*b) > 5))
        .count();
    assert!(different > 200, "building pixels {different}");
    assert_eq!(link.status().gpu_error, None);
    assert!(link.status().gpu_bytes <= MAX_RESIDENT_BYTES);
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("building.png")).unwrap();
        let mut enc = png::Encoder::new(file, 480, 320);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&pixels).unwrap();
    }
}
