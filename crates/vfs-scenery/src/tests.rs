use super::*;
use crate::mesh::geo;
use crate::trees::place_trees;
use glam::{DVec2, DVec3};
use std::{
    collections::{BTreeMap, BTreeSet},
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
    vector::{
        Building, Geometry, Landcover, Point, Polygon, Transportation, VectorFeature, VectorTile, Water,
        decode_tile,
    },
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
/// Maps the whole tile, and its buffer, as beach: every shore of its sea is one waves break on
/// (mesh.rs's `breaker_rings`).
fn all_beach(t: &mut VectorTile) {
    beach(t, &[(-64, -64), (4160, -64), (4160, 4160), (-64, 4160)]);
}
/// A beach mapped over `exterior`.
fn beach(t: &mut VectorTile, exterior: &[(i32, i32)]) {
    t.landcover.push(VectorFeature {
        id: None,
        ordinal: t.landcover.len() as u32,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon { exterior: ring(exterior), holes: Vec::new() }]),
        attributes: Landcover { class: Some("sand".into()), subclass: Some("beach".into()) },
    });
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
type EdgePoint = (i64, i64, i64);
fn edges(mesh: &BuildingMesh) -> BTreeMap<(EdgePoint, EdgePoint), usize> {
    let mut edges = BTreeMap::new();
    let point = |v: &BuildingVertex| {
        let p = v.position.map(|n| (f64::from(n) * 1000.0).round() as i64);
        (p[0], p[1], p[2])
    };
    for t in mesh.triangle_vertices() {
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            let (a, b) = (point(&t[a]), point(&t[b]));
            *edges.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
        }
    }
    edges
}
fn closed(mesh: &BuildingMesh) {
    assert!(edges(mesh).values().all(|n| *n == 2));
}
fn open_bottom(mesh: &BuildingMesh, expected: usize) {
    let e = edges(mesh);
    assert!(e.values().all(|n| *n == 1 || *n == 2));
    let open: Vec<_> = e.iter().filter(|(_, n)| **n == 1).collect();
    assert_eq!(open.len(), expected);
    let s = surface(0.0);
    for (&(a, b), _) in open {
        for (x, y, z) in [a, b] {
            let p = mesh.centre + DVec3::new(x as f64, y as f64, z as f64) / 1000.0;
            let ll = from_ecef(p.to_array());
            let msl = ll.altitude - s.geoid(ll.lat, ll.lon);
            assert!((msl - mesh.parts[0].base_msl).abs() < 0.01, "open edge above the buried foundation");
        }
    }
}
#[test]
fn simple_extrusion_has_closed_walls_outward_normals_and_lowest_foundation() {
    let s = surface(100.0);
    // 30 units square, some 13 m: too small for a parapet, and at 12 m too tall for a pitched roof.
    let small = tile(ring(&[(1000, 1000), (1030, 1000), (1030, 1030), (1000, 1030)]), Vec::new(), Some(12.0));
    let m = build_buildings(&small, &s).unwrap();
    assert_eq!(m.stats.buildings, 1);
    assert_eq!(m.parts.len(), 1);
    assert_eq!(m.triangles(), 10);
    assert_eq!((m.parts[0].roof_triangles, m.parts[0].floor_triangles, m.parts[0].wall_triangles), (2, 0, 8));
    assert_eq!(m.parts[0].base_msl, 100.0);
    for v in &m.vertices {
        assert!(world_position(&m, v).distance(m.bounds.0) <= m.bounds.1 + 1e-6);
    }
    open_bottom(&m, 4);
    let inside = m.vertices.iter().map(|v| world_position(&m, v)).sum::<DVec3>() / m.vertices.len() as f64;
    for tri in m.triangle_vertices() {
        let p = tri.map(|v| world_position(&m, &v));
        let n = DVec3::from_array(tri[0].normal().map(f64::from));
        assert!((n.length() - 1.0).abs() < 1e-5);
        assert!((p[1] - p[0]).cross(p[2] - p[0]).dot(n) > 0.0);
        assert!(((p[0] + p[1] + p[2]) / 3.0 - inside).dot(n) > 0.0, "face points into solid");
        for v in tri {
            assert!(
                v.position.iter().chain(v.normal().iter()).chain(v.albedo().iter()).all(|f| f.is_finite())
            );
            let ll = from_ecef(world_position(&m, &v).to_array());
            let h = ll.altitude - s.geoid(ll.lat, ll.lon);
            assert!((h - 100.0).abs() < 0.01 || (h - 112.0).abs() < 0.01);
        }
    }
}
/// The sea's shore takes a strip of surf 40 m out into the water along it, over the water, its
/// distance out rising from 0 at the shore to 1; the edges the tile's clipping cut get none, and
/// neither does a lake.
#[test]
fn surf_lines_the_seas_shore_but_not_its_cut_edges_or_a_lake() {
    let s = surface(-5.0);
    // The sea east of a shore along x = 2000, cut by the buffer's edges on its other sides.
    let sea = |class: &str| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2000, -64), (4160, -64), (4160, 4160), (2000, 4160)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
        });
        build_buildings(&t, &s).unwrap()
    };
    let m = sea("ocean");
    assert_eq!(m.stats.surf, 1, "{:?}", m.stats);
    let width = on_tile(key(), 2000.0, 2048.0).distance(on_tile(key(), 2001.0, 2048.0));
    let surf: Vec<&BuildingVertex> = m.vertices.iter().filter(|v| v.material() == SURF).collect();
    assert!(surf.len() >= 6, "{} surf vertices", surf.len());
    for v in surf {
        let p = world_position(&m, v);
        let at = xy(&m, p);
        let out = (at.x - 2000.0) * width;
        assert!((-0.1..40.1).contains(&out), "surf {out:.1} m out from the shore");
        assert!((f64::from(v.windows()) - out / 40.0).abs() < 0.01, "{} at {out:.1} m", v.windows());
        let ll = from_ecef(p.to_array());
        let msl = ll.altitude - s.geoid(ll.lat, ll.lon);
        assert!((msl - 1.8).abs() < 0.01, "surf {msl:.2} m up, over the sea's 1.75");
    }
    let lake = sea("lake");
    assert_eq!(lake.stats.surf, 0);
    assert!(lake.vertices.iter().all(|v| v.material() != SURF));
}

/// Surf breaks where waves run up a beach or onto rock, not against a quay: a straight shore with
/// a beach mapped along its northern half has surf there alone, its southern half counted as a
/// quay's; with nothing mapped along it, none at all (the downtown wharves' faces had shown pale
/// fans of surf on calm harbour water).
#[test]
fn quays_get_no_surf_where_beaches_do() {
    let s = surface(-5.0);
    let build = |beaches: &[&[(i32, i32)]]| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        for b in beaches {
            beach(&mut t, b);
        }
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2000, -64), (4160, -64), (4160, 4160), (2000, 4160)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        build_buildings(&t, &s).unwrap()
    };
    let surf_y = |m: &BuildingMesh| -> Vec<f64> {
        m.vertices.iter().filter(|v| v.material() == SURF).map(|v| xy(m, world_position(m, v)).y).collect()
    };
    // The beach on the land, 44 m deep, along the northern half.
    let half = build(&[&[(1900, -64), (2000, -64), (2000, 2048), (1900, 2048)]]);
    let ys = surf_y(&half);
    // A piece is at most 100 m, some 230 units, so the last one north of the middle reaches past it.
    assert!(!ys.is_empty() && ys.iter().all(|&y| y < 2048.0 + 230.0), "{:?}", half.stats);
    assert!(ys.iter().any(|&y| y < 1000.0));
    assert!(half.stats.quays > 0, "{:?}", half.stats);
    // A beach mapped out over the water from the coastline, 13 m, counts too.
    let seaward = build(&[&[(2000, -64), (2030, -64), (2030, 4160), (2000, 4160)]]);
    assert!(!surf_y(&seaward).is_empty(), "{:?}", seaward.stats);
    let quay = build(&[]);
    assert!(surf_y(&quay).is_empty() && quay.stats.quays > 0, "{:?}", quay.stats);
}

/// A shore is sheltered by shores in the next tile too: a sliver of harbour at the tile's east
/// edge, its west shore facing open water that runs on into the east neighbour, gets surf along
/// that shore on its own, and none once the neighbour shows the harbour's far shore 220 m out.
/// The tile records the neighbour it looked to, so it is built again when that one arrives.
#[test]
fn a_shore_is_sheltered_by_shores_in_the_next_tile() {
    let s = surface(-5.0);
    let sea = |key: TileKey, exterior: &[(i32, i32)]| {
        let mut t = decode_tile(key, "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: ring(exterior), holes: Vec::new() }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        t
    };
    let east_key = TileKey { x: key().x + 1, ..key() };
    let sliver = sea(key(), &[(3800, 1000), (4160, 1000), (4160, 2000), (3800, 2000)]);
    let rest = sea(east_key, &[(-64, 1000), (200, 1000), (200, 2000), (-64, 2000)]);
    // Surf along the west shore's middle, clear of the corners.
    let west_shore = |m: &BuildingMesh| {
        m.vertices
            .iter()
            .filter(|v| v.material() == SURF)
            .map(|v| xy(m, world_position(m, v)))
            .filter(|p| p.x < 3900.0 && (1300.0..1700.0).contains(&p.y))
            .count()
    };
    let alone = build_scenery(&sliver, &[], &s, &[]).unwrap();
    assert!(west_shore(&alone) > 0, "{:?}", alone.stats);
    assert!(alone.neighbours.contains(&east_key), "{:?}", alone.neighbours);
    let beside = build_scenery(&sliver, &[&rest], &s, &[]).unwrap();
    assert_eq!(west_shore(&beside), 0, "{:?}", beside.stats);
    assert!(beside.stats.sheltered > alone.stats.sheltered, "{:?} against {:?}", beside.stats, alone.stats);
}

/// Where the sea meets other water mapped as its own polygon, such as a river at its mouth, the
/// edge between them is no shore and gets no surf: a strip of the sea 460 m wide with land to its
/// west and a river to its east has surf along its western shore alone, where on its own it had
/// surf along both (in the KBOS marina view, a pale strip lay across open water where the
/// harbour's polygon meets the Charles's).
#[test]
fn where_the_sea_meets_a_river_there_is_no_surf() {
    let s = surface(-5.0);
    let water = |exterior: &[(i32, i32)], class: &str| VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon { exterior: ring(exterior), holes: Vec::new() }]),
        attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
    };
    let build = |river: bool| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(water(&[(1000, -64), (2048, -64), (2048, 4160), (1000, 4160)], "ocean"));
        if river {
            t.water.push(water(&[(2048, -64), (3000, -64), (3000, 4160), (2048, 4160)], "river"));
        }
        build_buildings(&t, &s).unwrap()
    };
    let surf_x = |m: &BuildingMesh| -> Vec<f64> {
        m.vertices.iter().filter(|v| v.material() == SURF).map(|v| xy(m, world_position(m, v)).x).collect()
    };
    let alone = build(false);
    let xs = surf_x(&alone);
    assert!(xs.iter().any(|&x| x < 1100.0) && xs.iter().any(|&x| x > 1950.0), "{:?}", alone.stats);
    let joined = build(true);
    assert!(joined.stats.joined > 0, "{:?}", joined.stats);
    let xs = surf_x(&joined);
    assert!(!xs.is_empty() && xs.iter().all(|&x| x < 1100.0), "surf off the western shore: {xs:?}");
}

/// Surf breaks where waves come in over open water: a channel's banks 130 m apart get none, and a
/// pier 45 m off a long shore shelters the pieces of it behind the pier, not the rest.
#[test]
fn sheltered_shores_get_no_surf() {
    let s = surface(-5.0);
    let sea = |exterior: &[(i32, i32)], pier: Option<&[(i32, i32)]>| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: ring(exterior), holes: Vec::new() }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        if let Some(pier) = pier {
            t.piers.push(VectorFeature {
                id: None,
                ordinal: 0,
                extent: 4096,
                geometry: Geometry::Polygons(vec![Polygon { exterior: ring(pier), holes: Vec::new() }]),
                attributes: Transportation { class: Some("pier".into()), ..Default::default() },
            });
        }
        build_buildings(&t, &s).unwrap()
    };
    // A channel 300 units, some 130 m, wide, its ends cut by the buffer.
    let channel = sea(&[(2000, -64), (2300, -64), (2300, 4160), (2000, 4160)], None);
    assert_eq!(channel.stats.surf, 0, "{:?}", channel.stats);
    assert!(channel.stats.sheltered > 0 && channel.vertices.iter().all(|v| v.material() != SURF));
    // The open sea east of a shore, with a pier 100 units off it along a sixth of it.
    let open = [(2000, -64), (4160, -64), (4160, 4160), (2000, 4160)];
    let pier = [(2100, 1500), (2100, 2200), (2140, 2200), (2140, 1500)];
    let (bare, sheltered) = (sea(&open, None), sea(&open, Some(&pier)));
    assert_eq!((bare.stats.surf, bare.stats.sheltered), (1, 0), "{:?}", bare.stats);
    assert!(sheltered.stats.surf == 1 && sheltered.stats.sheltered > 0, "{:?}", sheltered.stats);
    let strip = |m: &BuildingMesh| m.vertices.iter().filter(|v| v.material() == SURF).count();
    assert!(strip(&sheltered) < strip(&bare) && strip(&sheltered) > strip(&bare) / 2);
    // None of the surf left lies behind the pier.
    for v in sheltered.vertices.iter().filter(|v| v.material() == SURF) {
        let y = xy(&sheltered, world_position(&sheltered, v)).y;
        assert!(!(1600.0..2100.0).contains(&y), "surf at y {y} behind the pier");
    }
}

/// A narrow harbour basin's headwall faces straight down a long channel into open water: a single
/// straight-out ray finds fetch > 300 m, but the 3-ray ±30° fan's median hits the flanking walls
/// within 300 m and leaves the headwall without surf. Meanwhile an open beach with a single
/// perpendicular wall on one side keeps two open rays and therefore keeps its surf.
#[test]
fn a_narrow_basins_headwall_facing_down_channel_gets_no_surf() {
    let s = surface(-5.0);
    let sea = |exterior: &[(i32, i32)]| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: ring(exterior), holes: Vec::new() }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        build_buildings(&t, &s).unwrap()
    };
    // A dead-end harbour basin ~130 m wide (300 units in y) running > 1 km east to the tile's cut
    // edge (x = 4160). Its western headwall (x = 1000) faces straight down the open channel.
    let basin = sea(&[(1000, 1850), (4160, 1850), (4160, 2150), (1000, 2150)]);
    assert_eq!(basin.stats.surf, 0, "narrow basin should have no surf: {:?}", basin.stats);
    assert!(basin.stats.sheltered > 0 && basin.vertices.iter().all(|v| v.material() != SURF));

    // Remove the south flanking wall so the beach opens to the sea south and east while keeping
    // the north perpendicular headland (y = 1850): 2 of 3 rays stay open, so the west beach keeps
    // its surf even within 150 m of the corner.
    let corner_beach = sea(&[(1000, 1850), (4160, 1850), (4160, 4160), (1000, 4160)]);
    let near_corner = corner_beach
        .vertices
        .iter()
        .filter(|v| v.material() == SURF)
        .map(|v| xy(&corner_beach, world_position(&corner_beach, v)))
        .any(|p| p.x < 1050.0 && (1850.0..2150.0).contains(&p.y));
    assert!(near_corner, "open beach beside a single headland lost its surf: {:?}", corner_beach.stats);
}

/// From 60 m over a beach on a calm day, the sea's edge is white with surf, where the same shore on
/// a lake is not, and the water past the surf is as dark as the lake's.
#[test]
fn surf_whitens_the_seas_edge() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (240, 180);
    let frames = |class: &str| -> Option<Vec<Vec<u8>>> {
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        // Ground at the sea's 1.5 m, so a lake there stands where the sea does.
        let s = surface(1.5);
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        all_beach(&mut t);
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2000, -64), (4160, -64), (4160, 4160), (2000, 4160)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
        });
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        link.want([Arc::new(t)]).unwrap();
        // 80 m inland, looking east out to sea and 35 degrees down: the shore across the frame.
        let (lat, lon) = geo(key(), DVec2::new(1818.0, 2048.0), 4096);
        let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
        let up = -d;
        let forward = (e * 35_f64.to_radians().cos() - up * 35_f64.to_radians().sin()).normalize();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 60.0)),
            forward: forward.as_vec3(),
            up: (up - forward * forward.dot(up)).normalize().as_vec3(),
            fov_y: 50_f32.to_radians(),
            sun: (up * 0.7 - e * 0.5 + n * 0.5).normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        let shots = (0..12).map(|_| capture.frame(&inputs).unwrap()).collect();
        link.shutdown();
        Some(shots)
    };
    let Some(sea) = frames("ocean") else { return };
    let lake = frames("lake").unwrap();
    if let Ok(dir) = std::env::var("VFS_SCENERY_SHOTS") {
        for (name, shots) in [("surf.png", &sea), ("no-surf.png", &lake)] {
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap();
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(&shots[11])).unwrap();
        }
    }
    // By row, over the frames, the share of pixels the surf makes 20 levels brighter, and the
    // most it changes any.
    let luma = |p: &[u8]| (u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])) as f64 / 3.0;
    let width = SIZE.0 as usize * 4;
    let rows: Vec<(f64, f64)> = (0..SIZE.1 as usize)
        .map(|y| {
            let pairs = sea.iter().zip(&lake).flat_map(|(a, b)| {
                a[y * width..(y + 1) * width].chunks(4).zip(b[y * width..(y + 1) * width].chunks(4))
            });
            let (mut whiter, mut most, mut n) = (0.0, 0.0f64, 0.0);
            for (a, b) in pairs {
                let d = luma(a) - luma(b);
                whiter += f64::from(u8::from(d > 20.0));
                most = most.max(d.abs());
                n += 1.0;
            }
            (whiter / n, most)
        })
        .collect();
    let lit: f64 = rows.iter().map(|r| r.0).sum::<f64>() / rows.len() as f64;
    eprintln!("surf whitens {:.1}% of the frame", lit * 100.0);
    assert!(lit > 0.01, "no surf: {lit:.4}");
    // The sea past the surf, and the sky, are as the lake's.
    assert!(rows[..SIZE.1 as usize / 2].iter().all(|r| r.1 <= 2.0), "the open sea changes");
}

/// A building's windows count their storeys from its own foundation: every vertex of a building
/// carries one phase in its material, and the shader's height over the datum it gives (along the
/// tile's up, less the phase's storeys) is a whole number of storeys at the foundation, on ground
/// of any height.
#[test]
fn windows_count_storeys_from_the_foundation() {
    for ground in [0.0, 1.0, 37.3, 101.6] {
        let s = surface(ground);
        let m = build_buildings(&square(), &s).unwrap();
        let materials: std::collections::BTreeSet<i8> =
            m.vertices.iter().map(BuildingVertex::material).collect();
        assert_eq!(materials.len(), 1, "{materials:?}");
        let material = *materials.first().unwrap();
        assert!((-49..=0).contains(&material), "{material}");
        let up = DVec3::from_array(crate::pass::zenith(m.centre).to_array().map(f64::from));
        // As the shader decodes it, from the vertex's snorm normal.
        let (storey, raised) = m.vertices[0].storey_phase();
        assert!(!raised);
        let foundation = m
            .vertices
            .iter()
            .map(|v| DVec3::from_array(v.position.map(f64::from)).dot(up))
            .fold(f64::INFINITY, f64::min);
        let datum = (foundation - storey * crate::mesh::STOREY_M) / crate::mesh::STOREY_M;
        assert!(
            (datum - datum.round()).abs() < 0.02,
            "ground {ground}: the foundation {datum:.3} storeys up"
        );
    }
}
/// A flat roof is roofing, not its walls' colour: over a few dozen buildings, each roof's colour is
/// one of the flat roofs' palette, and they don't all take the same one.
#[test]
fn flat_roofs_take_roofing_colours() {
    let s = surface(100.0);
    // The roof's, not the plant's on it: the lowest of what faces up.
    let up_facing = |m: &BuildingMesh| -> Vec<[f32; 3]> {
        let up = m.centre.normalize();
        let level = |v: &BuildingVertex| from_ecef(world_position(m, v).to_array()).altitude;
        let facing: Vec<&BuildingVertex> = m
            .vertices
            .iter()
            .filter(|v| DVec3::from_array(v.normal().map(f64::from)).dot(up) > 0.99)
            .collect();
        let lowest = facing.iter().map(|v| level(v)).fold(f64::INFINITY, f64::min);
        facing.into_iter().filter(|v| level(v) < lowest + 0.01).map(BuildingVertex::albedo).collect()
    };
    let mut seen = std::collections::BTreeSet::new();
    for id in 0..24 {
        let mut t =
            tile(ring(&[(1000, 1000), (1200, 1000), (1200, 1200), (1000, 1200)]), Vec::new(), Some(20.0));
        t.buildings[0].id = Some(id);
        t.buildings[0].attributes.colour = Some("#a0522d".into());
        let m = build_buildings(&t, &s).unwrap();
        let roofs = up_facing(&m);
        assert!(!roofs.is_empty());
        for c in &roofs {
            let k = crate::mesh::FLAT_ROOF_PALETTE
                .iter()
                .position(|p| p.iter().zip(c).all(|(p, c)| (p - c).abs() < 0.003))
                .unwrap_or_else(|| panic!("building {id}: roof {c:?} isn't roofing"));
            seen.insert(k);
        }
    }
    assert!(seen.len() >= 4, "{seen:?}");
}

/// A house, 10 by 14 m and 7 m to its ridge, takes a pitched roof: closed but for its base, its
/// ridge 7 m up along its long sides and its eaves the roof's rise below, its slopes facing up and
/// out. Some houses are gabled, some hipped. A building too big, too odd in shape, on a raised base
/// or too low for a roof's rise keeps a flat one.
#[test]
fn small_houses_take_pitched_roofs_and_others_stay_flat() {
    let s = surface(100.0);
    // About 0.44 m a tile unit at this tile's latitude.
    let house = ring(&[(1000, 1000), (1032, 1000), (1032, 1023), (1000, 1023)]);
    let mut shapes = (0, 0);
    for id in 0..16 {
        let mut t = tile(house.clone(), Vec::new(), Some(7.0));
        t.buildings[0].id = Some(id);
        let m = build_buildings(&t, &s).unwrap();
        assert_eq!(m.stats.pitched, 1, "house {id}");
        open_bottom(&m, 4);
        let part = &m.parts[0];
        match (part.roof_triangles, part.wall_triangles) {
            (4, 10) => shapes.0 += 1,
            (6, 8) => shapes.1 += 1,
            other => panic!("house {id}: roof and wall triangles {other:?}"),
        }
        let up = m.centre.normalize();
        let heights: Vec<f64> = m
            .vertices
            .iter()
            .map(|v| {
                let ll = from_ecef(world_position(&m, v).to_array());
                ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0
            })
            .collect();
        let ridge = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!((ridge - 7.0).abs() < 0.01, "house {id}: ridge {ridge:.2} m up");
        // The eaves: the rise of a 22 to 40 degree pitch over half the 10 m width.
        let eave = heights.iter().copied().filter(|h| *h > 0.01 && *h < 6.99).fold(f64::INFINITY, f64::min);
        let rise = 7.0 - eave;
        assert!((1.9..4.3).contains(&rise), "house {id}: eaves {eave:.2} m up");
        for tri in m.triangle_vertices() {
            let n = DVec3::from_array(tri[0].normal().map(f64::from));
            let top = tri
                .map(|v| world_position(&m, &v))
                .iter()
                .map(|p| (*p - m.centre).dot(up))
                .fold(f64::MIN, f64::max);
            assert!(n.dot(up) > -0.05 || top < 1.0, "house {id}: a face looks down");
        }
        // The ridge runs along the long sides, east to west here: its two highest vertices, if
        // apart, lie on one line of latitude.
        let ridge_points: Vec<DVec3> = m
            .vertices
            .iter()
            .zip(&heights)
            .filter(|(_, h)| (**h - 7.0).abs() < 0.01)
            .map(|(v, _)| world_position(&m, v))
            .collect();
        let (a, b) = (
            ridge_points[0],
            ridge_points
                .iter()
                .copied()
                .max_by(|p, q| p.distance(ridge_points[0]).total_cmp(&q.distance(ridge_points[0])))
                .unwrap(),
        );
        if a.distance(b) > 0.5 {
            let (la, lb) = (from_ecef(a.to_array()), from_ecef(b.to_array()));
            assert!((la.lat - lb.lat).abs() * 6.37e6 < 0.05, "house {id}: the ridge isn't east to west");
        }
    }
    assert!(shapes.0 >= 6 && shapes.1 >= 2, "gabled and hipped houses: {shapes:?}");
    // Unpainted, a house is sided: its walls take the house palette.
    let m = build_buildings(&tile(house.clone(), Vec::new(), Some(7.0)), &s).unwrap();
    let up = m.centre.normalize();
    let walls: Vec<[f32; 3]> = m
        .vertices
        .iter()
        .filter(|v| DVec3::from_array(v.normal().map(f64::from)).dot(up).abs() < 0.1)
        .map(BuildingVertex::albedo)
        .collect();
    assert!(!walls.is_empty());
    assert!(walls.iter().all(|w| {
        crate::mesh::HOUSE_PALETTE.iter().any(|p| p.iter().zip(w).all(|(p, w)| (p - w).abs() < 0.003))
    }));

    let flat = |t: VectorTile| {
        let m = build_buildings(&t, &s).unwrap();
        assert_eq!((m.stats.polygons, m.stats.pitched), (1, 0));
        let up = m.centre.normalize();
        let level = |t: &[BuildingVertex; 3]| DVec3::from_array(t[0].normal().map(f64::from)).dot(up) > 0.99;
        // Its roof, and the top of each box of plant on it.
        assert_eq!(
            m.triangle_vertices().filter(level).count(),
            m.parts[0].roof_triangles + 2 * m.stats.plant,
            "a sloping roof"
        );
    };
    // 30 m square: too big for a house.
    flat(tile(ring(&[(1000, 1000), (1068, 1000), (1068, 1068), (1000, 1068)]), Vec::new(), Some(7.0)));
    // A U: eight corners.
    flat(tile(
        ring(&[
            (1000, 1000),
            (1032, 1000),
            (1032, 1023),
            (1024, 1023),
            (1024, 1010),
            (1008, 1010),
            (1008, 1023),
            (1000, 1023),
        ]),
        Vec::new(),
        Some(7.0),
    ));
    // A parallelogram: corners far from square.
    flat(tile(ring(&[(1000, 1000), (1032, 1000), (1047, 1023), (1015, 1023)]), Vec::new(), Some(7.0)));
    // A raised base.
    let mut raised = tile(house.clone(), Vec::new(), Some(7.0));
    raised.buildings[0].attributes.render_min_height = Some(3.0);
    flat(raised);
    // 3 m tall: no room for a rise over 2.4 m eaves.
    flat(tile(house, Vec::new(), Some(3.0)));
}
/// L-shaped houses, 7 m to the ridge, take cross-gabled roofs, closed but for their bases and wound
/// outward throughout. A 14 by 10 m main wing with a 7 m wide side wing off one of its long sides:
/// the main ridge at the house's height and the side wing's lower, at the same pitch, half its
/// width over the eaves, running on into the main roof to the valleys' meeting, half its width in
/// from the eaves. Two 7 m wide arms: the ridges meet. A 5 m wide side wing off the main wing's end
/// abuts its gable.
#[test]
fn l_shaped_houses_take_cross_gabled_roofs() {
    let s = surface(100.0);
    // Each L's corners, about 0.44 m a tile unit here, with its main wing's width and its side
    // wing's, both in tile units, its roof and wall triangles, its main roof's rise at 22 to 40
    // degrees and the tile points where the side wing's ridge ends, against the main roof and over
    // the far gable.
    let valley = ring(&[(1000, 1000), (1032, 1000), (1032, 1023), (1016, 1023), (1016, 1035), (1000, 1035)]);
    let arms = ring(&[(1000, 1000), (1032, 1000), (1032, 1016), (1016, 1016), (1016, 1035), (1000, 1035)]);
    let abutting =
        ring(&[(1000, 1000), (1044, 1000), (1044, 1012), (1032, 1012), (1032, 1023), (1000, 1023)]);
    for (footprint, width, side, triangles, rises, inner, far) in [
        // The main wing's far slope, its two gables and its near slope in four, around the
        // valleys; the side wing's four slopes and its gable; seven walls, the cut splitting one.
        (valley, 23.0, 16.0, (10, 17), 1.9..4.3, DVec2::new(1008.0, 1015.0), DVec2::new(1008.0, 1035.0)),
        // The main wing, the longer arm, 16 by 35, its far slope in three, split where the
        // ridges meet, and its near slope in three, around the valleys.
        (arms, 16.0, 16.0, (10, 17), 1.3..3.0, DVec2::new(1008.0, 1008.0), DVec2::new(1032.0, 1008.0)),
        // The main wing's far slope, its near slope in three, split where the side wing's runs on
        // from it, its far gable and its near gable in two, around the side wing's end; the side
        // wing's slopes and gable.
        (abutting, 23.0, 12.0, (9, 18), 1.9..4.3, DVec2::new(1032.0, 1006.0), DVec2::new(1044.0, 1006.0)),
    ] {
        for id in 0..16 {
            let mut t = tile(footprint.clone(), Vec::new(), Some(7.0));
            t.buildings[0].id = Some(id);
            let m = build_buildings(&t, &s).unwrap();
            assert_eq!(m.stats.pitched, 1, "house {id}");
            open_bottom(&m, 7);
            let part = &m.parts[0];
            assert_eq!((part.roof_triangles, part.wall_triangles), triangles, "house {id}");
            // Wound alike: no edge runs the same way in two triangles.
            let mut directed = std::collections::BTreeSet::new();
            for tri in m.triangle_vertices() {
                let p = tri.map(|v| v.position.map(|n| (f64::from(n) * 1000.0).round() as i64));
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    assert!(directed.insert((p[a], p[b])), "house {id}: faces wound against each other");
                }
            }
            let up = m.centre.normalize();
            for tri in m.triangle_vertices() {
                let n = DVec3::from_array(tri[0].normal().map(f64::from));
                let top = tri
                    .map(|v| world_position(&m, &v))
                    .iter()
                    .map(|p| (*p - m.centre).dot(up))
                    .fold(f64::MIN, f64::max);
                assert!(n.dot(up) > -0.05 || top < 1.0, "house {id}: a face looks down");
            }
            let points: Vec<(DVec2, f64)> = m
                .vertices
                .iter()
                .map(|v| {
                    let p = world_position(&m, v);
                    let ll = from_ecef(p.to_array());
                    (xy(&m, p), ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0)
                })
                .collect();
            let ridge = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            assert!((ridge - 7.0).abs() < 0.01, "house {id}: ridge {ridge:.2} m up");
            let eave = points.iter().map(|p| p.1).filter(|h| *h > 0.01).fold(f64::INFINITY, f64::min);
            assert!(rises.contains(&(7.0 - eave)), "house {id}: eaves {eave:.2} m up");
            let lower = eave + (7.0 - eave) * side / width;
            for end in [inner, far] {
                assert!(
                    points.iter().any(|(p, h)| p.distance(end) < 0.05 && (h - lower).abs() < 0.01),
                    "house {id}: no ridge end {lower:.2} m up at {end}"
                );
            }
        }
    }
}
#[test]
fn courtyard_roofs_and_floors_leave_holes_open() {
    let mut t = tile(
        ring(&[(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000)]),
        vec![ring(&[(1250, 1250), (1250, 1750), (1750, 1750), (1750, 1250)])],
        Some(20.0),
    );
    t.buildings[0].attributes.render_min_height = Some(2.0);
    let m = build_buildings(&t, &surface(0.0)).unwrap();
    // Behind a parapet round the courtyard as well as outside (16 triangles), with six boxes of
    // plant (72).
    assert_eq!(m.triangles(), 120);
    closed(&m);
    let part = &m.parts[0];
    assert_eq!(
        (part.roof_triangles, part.floor_triangles, part.wall_triangles, part.plant_triangles),
        (8, 8, 32, 72)
    );
    assert_eq!((m.stats.parapets, m.stats.plant), (1, 6));
    let up = m.centre.normalize();
    let mut roofs = 0;
    for tri in m.triangle_vertices() {
        let normal = DVec3::from_array(tri[0].normal().map(f64::from));
        if normal.dot(up).abs() > 0.9 {
            roofs += usize::from(normal.dot(up) > 0.9);
            let c = tri.map(|v| world_position(&m, &v)).into_iter().sum::<DVec3>() / 3.0;
            let p = xy(&m, c);
            assert!(
                !(p.x > 1250.01 && p.x < 1749.99 && p.y > 1250.01 && p.y < 1749.99),
                "roof covers hole at {p:?}"
            );
        }
    }
    assert_eq!(roofs, 8 + 2 * m.stats.plant);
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
    // Its parapet takes as many triangles as its walls, and six boxes of plant 72.
    let part = &m.parts[0];
    assert_eq!((part.roof_triangles, part.wall_triangles, part.plant_triangles), (2, 16, 72));
    assert_eq!(m.triangles(), 90);
    open_bottom(&m, 4);
}
/// A big flat roof lies behind a parapet, with plant on it. An 88 m square block 40 m tall: its
/// roof 0.9 m under its height, the walls standing on to it, windowed; the parapet's inner face
/// facing the roof, with no windows; seven boxes of plant, six and a lift overrun, standing on the
/// roof 2 m clear of its edges, with no windows; and the whole closed but for its base. A roof
/// under 1 000 m², or a building under three parapets tall, has neither.
#[test]
fn big_flat_roofs_lie_behind_parapets_with_plant() {
    let s = surface(100.0);
    let block = ring(&[(1000, 1000), (1200, 1000), (1200, 1200), (1000, 1200)]);
    let m = build_buildings(&tile(block.clone(), Vec::new(), Some(40.0)), &s).unwrap();
    assert_eq!((m.stats.parapets, m.stats.plant), (1, 7));
    let part = &m.parts[0];
    assert_eq!((part.roof_triangles, part.wall_triangles, part.plant_triangles), (2, 16, 84));
    open_bottom(&m, 4);
    let up = m.centre.normalize();
    let height = |v: &BuildingVertex| {
        let ll = from_ecef(world_position(&m, v).to_array());
        ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0
    };
    let roof = 40.0 - 0.9;
    // 2 m in tile units at this latitude, about 0.44 m a unit.
    let margin = 2.0 / 0.4416;
    let (mut roofs, mut walls, mut parapets, mut plant) = (0, 0, 0, 0);
    for tri in m.triangle_vertices() {
        let n = DVec3::from_array(tri[0].normal().map(f64::from));
        let h = tri.map(|v| height(&v));
        let centroid = tri.map(|v| world_position(&m, &v)).into_iter().sum::<DVec3>() / 3.0;
        let p = xy(&m, centroid);
        let middle = DVec2::splat(1100.0) - p;
        // How the face's normal runs across the tile's grid: east is x, north is minus y.
        let ll = from_ecef(centroid.to_array());
        let [north, east, _] = ned_basis(ll.lat, ll.lon).map(DVec3::from);
        let across = DVec2::new(n.dot(east), -n.dot(north));
        let level = |a: f64| h.iter().all(|h| (h - a).abs() < 0.01);
        if n.dot(up) > 0.99 && level(roof) {
            roofs += 1;
        } else if n.dot(up).abs() < 0.01 && tri[0].windows() > 0.0 {
            walls += 1;
            assert!(h.iter().all(|h| h.abs() < 0.01 || (h - 40.0).abs() < 0.01), "{h:?}");
            assert!(across.dot(middle) < 0.0, "a wall facing in");
        } else if n.dot(up).abs() < 0.01 && h.iter().all(|h| (roof - 0.01..40.01).contains(h)) {
            parapets += 1;
            assert_eq!(tri[0].windows(), 0.0);
            assert!(h.iter().any(|h| (h - 40.0).abs() < 0.01), "{h:?}");
            assert!(across.dot(middle) > 0.0, "a parapet facing out");
        } else {
            plant += 1;
            assert_eq!(tri[0].windows(), 0.0);
            assert!(h.iter().all(|h| *h > roof - 0.01 && *h < roof + 3.51), "{h:?}");
            for v in tri {
                let q = xy(&m, world_position(&m, &v));
                assert!(
                    q.min_element() > 1000.0 + margin - 0.5 && q.max_element() < 1200.0 - margin + 0.5,
                    "{q:?}"
                );
            }
        }
    }
    assert_eq!((roofs, walls, parapets, plant), (2, 8, 8, 84));
    // Too small, some 700 m², and too low.
    let small = ring(&[(1000, 1000), (1060, 1000), (1060, 1060), (1000, 1060)]);
    let m = build_buildings(&tile(small, Vec::new(), Some(12.0)), &s).unwrap();
    assert_eq!((m.stats.parapets, m.stats.plant, m.triangles()), (0, 0, 10));
    let m = build_buildings(&tile(block, Vec::new(), Some(2.5)), &s).unwrap();
    assert_eq!((m.stats.parapets, m.stats.plant, m.triangles()), (0, 0, 10));
}

/// Roof dressing takes the room a tile has left: buildings across its edges first, so the tiles
/// either side agree, then the biggest roofs, each while it fits. A tile whose footprints fill it
/// dresses none; one with room dresses every big enough flat roof.
#[test]
fn roof_dressing_goes_to_the_biggest_roofs_while_it_fits() {
    use crate::mesh::{Dressing, choose_dressing, dressed_roofs};
    let roof = |across, area_m2, index, cost| Dressing { across, area_m2, part: (index, 0), cost };
    let candidates = || {
        vec![
            roof(false, 500.0, 0, 50),
            roof(false, 2_000.0, 1, 80),
            roof(true, 300.0, 2, 40),
            roof(false, 900.0, 3, 30),
        ]
    };
    let chosen = |room| choose_dressing(candidates(), room).into_iter().map(|(i, _)| i).collect::<Vec<_>>();
    assert_eq!(chosen(1_000), [0, 1, 2, 3]);
    // The building across the edge, then the biggest roof; the next doesn't fit, a smaller one does.
    assert_eq!(chosen(150), [1, 2, 3]);
    assert_eq!(chosen(120), [1, 2]);
    // With a triangle less, the biggest no longer fits after the building across the edge.
    assert_eq!(chosen(119), [2, 3]);
    assert_eq!(chosen(39), [3]);
    assert_eq!(chosen(29), Vec::<usize>::new());

    let mut t = tile(ring(&[(1000, 1000), (1200, 1000), (1200, 1200), (1000, 1200)]), Vec::new(), Some(20.0));
    assert_eq!(dressed_roofs(&t), [(0, 0)].into());
    // Footprints enough to fill the tile alone, each too small to dress.
    let filler: Vec<Point> = (0..32)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 32.0;
            Point { x: 2500 + (10.0 * a.cos()).round() as i32, y: 2500 - (10.0 * a.sin()).round() as i32 }
        })
        .collect();
    for _ in 0..MAX_TILE_TRIANGLES / 100 {
        t.buildings.push(VectorFeature {
            id: None,
            ordinal: t.buildings.len() as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: filler.clone(), holes: Vec::new() }]),
            attributes: Building { render_height: Some(10.0), ..Building::default() },
        });
    }
    assert!(dressed_roofs(&t).is_empty());
}

#[test]
fn attribute_heights_defaults_hide_and_colour_are_bounded() {
    let s = surface(0.0);
    let mut t = square();
    t.buildings[0].attributes.render_min_height = Some(4.0);
    t.buildings[0].attributes.colour = Some("#ffffff".into());
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!((m.parts[0].min_height, m.parts[0].height), (4.0, 10.0));
    closed(&m);
    assert!(m.vertices.iter().all(|v| v.albedo().iter().all(|c| *c >= 0.022 && *c <= 0.652)));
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
/// A building whose courtyard's corners lie in line with others, or touch its wall or another
/// courtyard at a corner, is drawn whole. One whose courtyard crosses its wall is left out.
#[test]
fn a_courtyard_may_touch_a_wall_at_a_corner_but_not_cross_it() {
    let s = surface(0.0);
    let square = [(1000, 1000), (2000, 1000), (2000, 2000), (1000, 2000)];
    let court = |x: i32, y: i32| ring(&[(x, y), (x, y + 100), (x + 100, y + 100), (x + 100, y)]);
    // A notch 100 deep in its northern wall, and a courtyard with every corner inside whose edge cuts it.
    let notched =
        [(1000, 1000), (1450, 1000), (1500, 1100), (1550, 1000), (2000, 1000), (2000, 2000), (1000, 2000)];
    let across = ring(&[(1300, 1050), (1300, 1200), (1700, 1200), (1700, 1050)]);
    let diamond = |x: i32, y: i32| ring(&[(x, y), (x + 50, y + 100), (x + 100, y), (x + 50, y - 100)]);
    for (name, outer, holes, drawn) in [
        ("a courtyard by itself", &square[..], vec![court(1500, 1500)], true),
        ("four in a row", &square, (0..4).map(|i| court(1100 + 200 * i, 1500)).collect(), true),
        (
            "a corner on the wall's own corner",
            &square,
            vec![ring(&[(1000, 1000), (1100, 1200), (1200, 1100)])],
            true,
        ),
        ("two corner to corner", &square, vec![court(1300, 1300), court(1400, 1400)], true),
        ("one across a notch", &notched, vec![across], false),
        ("one across the wall", &square, vec![diamond(1950, 1500)], false),
        ("two across each other", &square, vec![court(1300, 1300), court(1350, 1350)], false),
        ("one outside", &square, vec![court(2500, 1500)], false),
    ] {
        let area = |r: &[Point]| {
            let next = r.iter().cycle().skip(1);
            let twice = r
                .iter()
                .zip(next)
                .map(|(a, b)| f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y));
            (twice.take(r.len()).sum::<f64>() / 2.0).abs()
        };
        let whole = area(&ring(outer)) - holes.iter().map(|h| area(h)).sum::<f64>();
        let m = build_buildings(&tile(ring(outer), holes, Some(10.0)), &s).unwrap();
        assert_eq!((m.stats.polygons, m.stats.invalid), (usize::from(drawn), usize::from(!drawn)), "{name}");
        let Some(part) = m.parts.first() else { continue };
        let roof: f64 = m
            .triangle_vertices()
            .skip(part.first_index / 3)
            .take(part.roof_triangles)
            .map(|t| {
                let [a, b, c] = t.map(|v| xy(&m, world_position(&m, &v)));
                (b - a).perp_dot(c - a).abs() / 2.0
            })
            .sum();
        assert!((roof / whole - 1.0).abs() < 1e-3, "{name}: {roof} of {whole}");
    }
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
/// The shader takes a wall triangle's first vertex as the wall's foot (`base`, for its street
/// storey's shopfronts and its floors at night): every wall triangle starts at the foot, including
/// those of walls the tile's edge cut, and a raised part says so in its material. Cut after it was
/// split in two, a wall's triangle that lost its foot corner started up the wall: 2.7 m up on the
/// first building's southern wall, 24 m on the second's, which lies mostly in the next tile
/// (Antigravity found it).
#[test]
fn wall_triangles_start_at_their_foot() {
    let s = surface(0.0);
    // Each with the walls it has in the tile: the first's eastern one and its cut northern and
    // southern ones, the second's the same, the third's, over the tile's corner, its eastern and
    // northern ones, cut.
    for (footprint, in_tile) in [
        ([(-100, 1000), (1000, 1000), (1000, 1300), (-100, 1300)], 3),
        ([(-200, 1000), (50, 1000), (50, 1300), (-200, 1300)], 3),
        ([(-200, -150), (60, -150), (60, 120), (-200, 120)], 2),
    ] {
        let mut t = tile(ring(&footprint), Vec::new(), Some(30.0));
        let m = build_buildings(&t, &s).unwrap();
        let up = m.centre.normalize();
        let msl = |v: &BuildingVertex| {
            let ll = from_ecef(world_position(&m, v).to_array());
            ll.altitude - s.geoid(ll.lat, ll.lon)
        };
        let mut walls = 0;
        for tri in m.triangle_vertices() {
            let n = DVec3::from_array(tri[0].normal().map(f64::from));
            if n.dot(up).abs() < 0.1 && tri[0].windows() > 0.0 {
                walls += 1;
                let h = tri.map(|v| msl(&v));
                assert!(h[0].abs() < 0.05, "{footprint:?}: {h:?}");
            }
            assert!(!tri[0].storey_phase().1);
        }
        // Two triangles a wall, cut or not.
        assert_eq!(walls, 2 * in_tile, "{footprint:?}");
        t.buildings[0].attributes.render_min_height = Some(4.0);
        let m = build_buildings(&t, &s).unwrap();
        assert!(m.vertices.iter().all(|v| v.storey_phase().1));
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
    // The parapet's inner face on the boundary has one owner too, and its plant stands in the tile
    // it lies in.
    assert_eq!(a.parts[0].wall_triangles, 12);
    assert_eq!(b.parts[0].wall_triangles, 4);
    assert!(a.parts[0].plant_triangles > 0 && b.parts[0].plant_triangles == 0);
    assert_eq!(a.triangles() + b.triangles(), 18 + a.parts[0].plant_triangles);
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
    for y in [0, (1 << 14) - 1] {
        // On its own raster, a footprint at the tile's west edge takes its border texels from the
        // raster across the antimeridian.
        let mut s = surface(100.0);
        s.insert_tile(Arc::new(
            TerrainTile::from_heights(TileKey { z: 14, x: 0, y }, vec![100.0; TILE_SIZE * TILE_SIZE])
                .unwrap(),
        ))
        .unwrap();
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
        assert!(m.vertices.iter().all(|v| v.position.iter().chain(v.normal().iter()).all(|f| f.is_finite())));
    }
}
/// The mesher takes a point a unit or more inside its tile to be on that elevation tile without
/// working it out; it is, at any latitude and either side of the antimeridian, for any extent.
#[test]
fn points_inside_a_tile_are_on_its_contact_tile() {
    let n = 1_u32 << 14;
    let mut checked = 0;
    for (x, y) in
        [(4960, 6059), (3072, 5940), (0, 8191), (n - 1, 8192), (8192, 0), (100, n - 1), (12000, 3000)]
    {
        let key = TileKey::new(14, x, y).unwrap();
        for extent in [4096_u32, 512, 8192] {
            let e = extent as i32;
            let mut coords: Vec<i32> = (1..e - 1).step_by(37).collect();
            coords.extend([1, 2, e / 2, e - 3, e - 2]);
            for &px in &coords {
                for &py in &coords {
                    let p = Point { x: px, y: py };
                    let (lat, lon) = geo(key, DVec2::new(px.into(), py.into()), extent);
                    assert_eq!(TileKey::at(lat, lon, 14).ok(), Some(key), "{key:?} {extent} {px},{py}");
                    assert_eq!(crate::mesh::contact_tile(key, p, extent), Some(key));
                    checked += 1;
                }
            }
            // Points on and past the edges are worked out.
            for p in [Point { x: 0, y: e / 2 }, Point { x: e, y: e / 2 }, Point { x: e / 2, y: -5 }] {
                let (lat, lon) = geo(key, DVec2::new(p.x.into(), p.y.into()), extent);
                assert_eq!(crate::mesh::contact_tile(key, p, extent), TileKey::at(lat, lon, 14).ok());
            }
            // So are points off the grid, which rounding could carry over an edge: half a unit
            // inside the east edge rounds onto the next tile, but lies on this one.
            let f = f64::from(extent);
            for at in [
                DVec2::new(f - 0.4, f / 2.0),
                DVec2::new(0.3, 17.25),
                DVec2::new(f / 2.0 + 0.37, f - 1.0 - 1e-9),
                DVec2::new(1.0, 1.0),
                DVec2::new(f + 0.2, f / 3.0),
                DVec2::new(-0.2, -0.2),
            ] {
                let (lat, lon) = geo(key, at, extent);
                assert_eq!(
                    crate::mesh::contact_tile_near(key, at, extent),
                    TileKey::at(lat, lon, 14).ok(),
                    "{at}"
                );
            }
            assert_eq!(crate::mesh::contact_tile_near(key, DVec2::new(f - 0.4, f / 2.0), extent), Some(key));
        }
    }
    assert!(checked > 100_000, "{checked}");
}
#[test]
fn kbos_fixture_mesh_counts_finite_vertices_and_anchor_measurement() {
    let bytes = include_bytes!("../../vfs-world/tests/fixtures/vector/kbos-14-4960-6059.pbf");
    let t = decode_tile(key(), "fixture", bytes).unwrap();
    let s = surface(100.0);
    let now = Instant::now();
    let m = build_buildings(&t, &s).unwrap();
    eprintln!(
        "KBOS scenery: stats={:?}, parts={}, triangles={}, vertices={}, bytes={}, gpu_bytes={}, wall/roof/floor={:?}, time={:?}",
        m.stats,
        m.parts.len(),
        m.triangles(),
        m.vertices.len(),
        m.bytes(),
        m.gpu_bytes(),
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
    // The tile's two water polygons follow its buildings. The buildings were 2 914 triangles (8 742
    // elements) before pitched roofs, which add each house's sloping faces and gable ends: 3 304
    // with the 97 four-cornered houses', and 521 more with the 50 L-shaped houses' cross gables.
    // The tile's one pier, mapped as a line, stands after them as a dock in three pieces, 24
    // triangles. Two flat roofs of 1 000 m² or more lie behind parapets, 164 triangles of their
    // inner faces, and five boxes of plant stand on them, 60. A wall the tile's edge cuts is cut
    // before it is split in two, so it takes two triangles: the 51 cut ones had taken three. Three houses
    // over the tile's edges changed between hip and gable once their halves had to agree, one triangle
    // more in walls and one less in roofs.
    assert_eq!(m.stats.piers, 3);
    assert_eq!((m.stats.parapets, m.stats.plant), (2, 5));
    assert_eq!(m.parts.iter().map(|p| p.plant_triangles).sum::<usize>(), 60);
    assert_eq!(m.water_first, 12066);
    assert_eq!(m.water_first / 3, 4022);
    assert_eq!(m.stats.water, 2);
    assert_eq!(m.stats.pitched, 147);
    // The sea's shore edges with surf in the tile, 33 of them, take 68 triangles after the
    // water's 206: those with a beach, sand or rock mapped at the water's edge. 141 pieces of shore
    // with none are a quay's or a seawall's and get no surf; until then 134 edges took 285. Before
    // sheltered shores lost their surf, 173 edges took 354. Of the pieces with a beach, 13 are
    // sheltered by the 3-ray ±30° median fetch (41 of all the pieces were, before the beaches
    // were asked for).
    assert_eq!((m.stats.surf, m.stats.sheltered, m.stats.quays), (33, 13, 141));
    assert_eq!(m.triangles(), 4296);
    assert!(m.gpu_bytes() < m.element_count() * 20);
    assert_eq!(
        m.parts.iter().fold((0, 0, 0), |(w, r, f), p| (
            w + p.wall_triangles,
            r + p.roof_triangles,
            f + p.floor_triangles
        )),
        (2676, 1262, 0)
    );
    for part in &m.parts {
        assert_eq!(part.base_msl, 100.0);
        assert!(part.wall_triangles > 0 && part.roof_triangles > 0);
    }
    assert!(m.vertices.iter().all(|v| v.position.iter().chain(v.normal().iter()).all(|n| n.is_finite())));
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
    for i in 0..12 {
        let mut t = square();
        t.key.x += i;
        many.push(Arc::new(t));
    }
    link.want(many).unwrap();
    // Unpolled, the worker builds on until a frame's worth of uploads waits (it had stopped at
    // two, holding a software renderer's mesher to two builds a frame), then blocks.
    let start = Instant::now();
    while link.status().prepared_tiles < crate::pass::MAX_TILE_UPLOADS {
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(link.status().prepared_tiles, crate::pass::MAX_TILE_UPLOADS);
    // The worker has filled its result channel; shutdown must not need a consumer.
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
    let Some(mut capture) = Capture::for_test(480, 320) else {
        return;
    };
    if !capture.gpu().runs_capture_checks() {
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

#[test]
fn compact_indices_preserve_order_chunk_and_pad_uploads() {
    assert_eq!(size_of::<BuildingVertex>(), 20);
    let vertex = |i: u32| BuildingVertex {
        position: [i as f32, 0.0, 0.0],
        normal: [0, 0, 127, 0],
        albedo: [80, 90, 100, 255],
    };
    let mut distinct = vec![vertex(0), vertex(1), vertex(2)];
    assert!(matches!(crate::indices::compact(&mut distinct), BuildingIndices::None));
    // Each triangle of new vertices drawn twice in a row, as a mesh's neighbouring triangles share
    // theirs: a chunk boundary separates only what lies far apart in the order.
    for count in [3, 65535, 65538, 140_001] {
        let unique: Vec<_> = (0..count).map(vertex).collect();
        let mut raw: Vec<BuildingVertex> =
            unique.chunks(3).flat_map(|t| t.iter().chain(t).copied()).collect();
        // Three vertices repeated three times deliberately yields an odd u16 index count.
        if count == 3 {
            raw.extend_from_slice(&unique);
        }
        let original = raw.clone();
        let indices = crate::indices::compact(&mut raw);
        assert_eq!(indices.len(), original.len());
        assert_eq!(indices.as_bytes().len() % 4, 0);
        assert!(matches!(indices, BuildingIndices::U16 { .. }));
        let chunks = indices.chunks();
        assert_eq!(chunks[0], (0, 0));
        // Each chunk starts at a triangle and reaches at most 65 536 vertices; up to that, one.
        for (k, &(first, base)) in chunks.iter().enumerate() {
            assert_eq!(first % 3, 0);
            let next = chunks.get(k + 1).map_or(raw.len() as u32, |c| c.1);
            assert!(next - base <= 65536, "{count}: chunk {k} of {} vertices", next - base);
        }
        if count <= 65536 {
            assert_eq!((raw.len(), chunks.len()), (count as usize, 1));
        } else {
            assert!(chunks.len() >= 2, "{count}: {chunks:?}");
        }
        for (i, v) in original.iter().enumerate() {
            assert_eq!(bytemuck::bytes_of(v), bytemuck::bytes_of(&raw[indices.at(i)]));
        }
    }
}

/// A tile of more vertices than u16 indices reach is drawn in chunks, each from its own place in the
/// vertex buffer: 625 towers, some 75 000 vertices and two chunks, against a tile of only its last
/// 75, which lie in the first's second chunk and in the other's only one; seen from above, those
/// towers' rows are the same in both.
#[test]
fn a_tile_drawn_in_chunks_draws_every_chunk_in_place() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 320);
    // Each tower its place's id in both tiles, as its colours go by its id.
    let tower = |t: &mut VectorTile, id: u64, cx: i32, cy: i32| {
        let exterior = (0..34)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 34.0;
                Point { x: cx + (16.0 * a.cos()).round() as i32, y: cy - (16.0 * a.sin()).round() as i32 }
            })
            .collect();
        t.buildings.push(VectorFeature {
            id: Some(id),
            ordinal: t.buildings.len() as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior, holes: Vec::new() }]),
            attributes: Building { render_height: Some(30.0), ..Building::default() },
        });
    };
    let places: Vec<(u64, i32, i32)> = (0..25)
        .flat_map(|row| (0..25).map(move |col| ((row * 25 + col) as u64, 300 + col * 140, 300 + row * 140)))
        .collect();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let render = |towers: &[(u64, i32, i32)]| -> Option<(Vec<u8>, usize)> {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        for &(id, x, y) in towers {
            tower(&mut t, id, x, y);
        }
        let s = surface(-surface(0.0).geoid(lat, lon) as f32);
        let chunks = build_buildings(&t, &s).unwrap().indices.chunks().len();
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        capture.add_reference_ground();
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        link.want([Arc::new(t)]).unwrap();
        let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
        let up = -d;
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 3000.0)),
            forward: (-up).as_vec3(),
            up: n.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: up.as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
        }
        capture.frame(&inputs).unwrap();
        let pixels = capture.frame(&inputs).unwrap();
        link.shutdown();
        Some((pixels, chunks))
    };
    let Some((all, chunks)) = render(&places) else { return };
    let (last, alone) = render(&places[550..]).unwrap();
    assert!(chunks >= 2 && alone == 1, "{chunks} and {alone} chunks");
    // The last three rows' towers, the bottom of the frame looking down with north up: compare the
    // frame from halfway between the 22nd row and the 23rd.
    let row_y = |y: f64| {
        let (lat_y, _) = geo(key(), DVec2::new(2048.0, y), 4096);
        let metres = (lat - lat_y) * 6_371_000.0;
        let half = 3000.0 * 20_f64.to_radians().tan();
        ((0.5 + metres / (2.0 * half)) * f64::from(SIZE.1)) as u32
    };
    let from = row_y(300.0 + 22.0 * 140.0 - 70.0).min(SIZE.1 - 1);
    let mut differ = 0;
    for y in from..SIZE.1 {
        for x in 0..SIZE.0 {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            let d = (0..3).map(|c| (i32::from(all[i + c]) - i32::from(last[i + c])).abs()).max().unwrap();
            differ += usize::from(d > 2);
        }
    }
    eprintln!(
        "chunks {chunks}: {differ} of the last rows' pixels differ from the tile of them alone (from row {from})"
    );
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        for (name, px) in [("chunks-all.png", &all), ("chunks-last.png", &last)] {
            let file = std::fs::File::create(std::path::Path::new(&out).join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(px).unwrap();
        }
    }
    assert!(from < SIZE.1 - 20, "{from}");
    assert_eq!(differ, 0);
}
#[test]
fn nearest_admission_is_atomic_and_cannot_evict_a_nearer_tile() {
    use vfs_world::residency::make_room;
    let k = |x| TileKey { x, ..key() };
    let residents = || [(k(10), 50, 9.0), (k(20), 50, 4.0)];
    assert_eq!(make_room(100, 100, k(1), 40, 1.0, residents()), Some(vec![k(10)]));
    assert_eq!(make_room(100, 100, k(1), 60, 1.0, residents()), Some(vec![k(10), k(20)]));
    assert_eq!(make_room(100, 100, k(1), 60, 5.0, residents()), None);
    assert_eq!(make_room(100, 100, k(1), 101, 0.0, residents()), None);
    assert_eq!(make_room(100, 100, k(1), 10, 100.0, residents()), None);
    assert_eq!(make_room(20, 100, k(1), 80, 100.0, [(k(10), 20, 0.0)]), Some(vec![]));
    assert_eq!(make_room(100, 100, k(30), 50, 4.0, [(k(20), 100, 4.0)]), None);
}
#[test]
fn worker_builds_nearest_the_explicit_focus_before_key_order() {
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(100.0)))).unwrap();
    let mut far = square();
    far.key.x += 3;
    let here = crate::mesh::tile_centre(far.key);
    link.set_focus(here).unwrap();
    assert!(link.set_focus(DVec3::splat(f64::NAN)).is_err());
    assert_eq!(link.snapshot(DVec3::ZERO).2, here);
    let desired = far.key;
    link.want([Arc::new(square()), Arc::new(far)]).unwrap();
    assert_eq!(await_mesh(&link, |_| true).key, desired);
    link.shutdown();
}

#[test]
fn hardware_gbuffer_residency_evicts_farthest_and_rebuilds_after_focus_moves() {
    use vfs_render::{Capture, FrameView, GeometryPass};
    let Some(capture) = Capture::for_test(64, 64) else {
        return;
    };
    if !capture.gpu().runs_capture_checks() {
        return;
    }
    let s = surface(100.0);
    let budget = build_buildings(&square(), &s).unwrap().gpu_bytes();
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    let mut far = square();
    far.key.x += 3;
    let far_key = far.key;
    let mut layout_capture = capture;
    let layout = layout_capture.renderer_mut().view_layout().clone();
    let mut pass = Buildings::new(layout_capture.gpu(), &layout, Arc::clone(&link)).test_budget(budget);
    let view = FrameView {
        eye_ecef: crate::mesh::tile_centre(key()),
        view_proj: glam::Mat4::IDENTITY,
        sun_ecef: glam::Vec3::Z,
        frame: 0,
        viewport: (64, 64),
        output: (64, 64),
        fov_y: 1.0,
        cascades: None,
        dt: 1.0 / 60.0,
    };
    link.set_focus(crate::mesh::tile_centre(far_key)).unwrap();
    link.want([Arc::new(square()), Arc::new(far)]).unwrap();
    let start = Instant::now();
    while link.status().deferred_tiles != 1 || link.status().pending != 0 {
        pass.prepare(layout_capture.gpu(), &view);
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    assert_eq!(pass.resident_keys(), vec![far_key]);
    assert_eq!(link.status().gpu_error, None);
    link.set_focus(crate::mesh::tile_centre(key())).unwrap();
    let start = Instant::now();
    while pass.resident_keys() != vec![key()] || link.status().pending != 0 {
        pass.prepare(layout_capture.gpu(), &view);
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    assert_eq!(link.status().evictions, 1);
    for _ in 0..20 {
        pass.prepare(layout_capture.gpu(), &view);
        std::thread::yield_now();
    }
    assert_eq!(link.status().evictions, 1);
    assert_eq!(link.status().pending, 0);
    assert_eq!(link.status().gpu_bytes, budget);
    assert_eq!(link.status().gpu_error, None);
    link.shutdown();
}

/// `tile` with a square of water of `class` beside its buildings.
fn with_water(mut tile: VectorTile, class: &str) -> VectorTile {
    tile.water.push(VectorFeature {
        id: None,
        ordinal: 3,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(2500, 2500), (3500, 2500), (3500, 3500), (2500, 3500)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some(class.to_owned()), intermittent: None, brunnel: None },
    });
    tile
}

/// A pier stands over the water it is built out into: a flat deck 1.5 m over the sea's drawn level
/// (or, inland, over the ground round it), its sides down a metre under the lowest ground there,
/// and by the coast under the sea's level too, into the water (not, inland, to the sea's level),
/// with the buildings ahead of the water and no windows.
#[test]
fn piers_stand_over_the_water() {
    for (class, ground, deck) in [("ocean", 0.0, 1.5 + 0.25 + 1.5), ("lake", 100.0, 101.5)] {
        let s = surface(ground as f32);
        let mut t = with_water(decode_tile(key(), "test", &[]).unwrap(), class);
        t.piers.push(VectorFeature {
            id: Some(7),
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2700, 2900), (2700, 3000), (3300, 3000), (3300, 2900)]),
                holes: Vec::new(),
            }]),
            attributes: Transportation { class: Some("pier".into()), ..Default::default() },
        });
        let m = build_buildings(&t, &s).unwrap();
        assert_eq!(m.stats.piers, 1, "{class}: {:?}", m.stats);
        let heights: Vec<(usize, f64)> = m
            .triangle_vertices()
            .enumerate()
            .flat_map(|(i, t)| t.map(|v| (i * 3, v)))
            .filter(|(_, v)| v.material() == BUILDING && v.windows() == 0.0)
            .map(|(i, v)| (i, msl(&s, world_position(&m, &v))))
            .collect();
        assert!(!heights.is_empty() && heights.iter().all(|&(i, _)| i < m.water_first));
        let top = heights.iter().map(|h| h.1).fold(f64::NEG_INFINITY, f64::max);
        let foot = heights.iter().map(|h| h.1).fold(f64::INFINITY, f64::min);
        assert!((top - deck).abs() < 1e-2, "{class}: deck at {top} for {deck}");
        assert!((foot - (ground - 1.0)).abs() < 1e-2, "{class}: foot at {foot}");
        assert!(m.stats.water >= 1);
    }
    // A sea pier over ground the elevation puts 4 m up, over its outline: its deck stands over
    // that, and its sides still reach under the sea's drawn level.
    let s = surface(4.0);
    let mut t = with_water(decode_tile(key(), "test", &[]).unwrap(), "ocean");
    t.piers.push(VectorFeature {
        id: Some(7),
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(2700, 2900), (2700, 3000), (3300, 3000), (3300, 2900)]),
            holes: Vec::new(),
        }]),
        attributes: Transportation { class: Some("pier".into()), ..Default::default() },
    });
    let m = build_buildings(&t, &s).unwrap();
    let heights: Vec<f64> = m
        .vertices
        .iter()
        .filter(|v| v.material() == BUILDING && v.windows() == 0.0)
        .map(|v| msl(&s, world_position(&m, v)))
        .collect();
    let (top, foot) =
        heights.iter().fold((f64::NEG_INFINITY, f64::INFINITY), |(t, f), &h| (t.max(h), f.min(h)));
    assert!((top - 5.5).abs() < 1e-2 && (foot - 0.75).abs() < 1e-2, "deck {top}, foot {foot}");
}

/// A dock mapped as a line (class pier) stands over the sea as a deck 3 m wide, a metre over the
/// sea's drawn level, its slab reaching under the water, with no windows and ahead of the water.
#[test]
fn docks_mapped_as_lines_stand_over_the_water() {
    let s = surface(0.0);
    let mut t = with_water(decode_tile(key(), "test", &[]).unwrap(), "ocean");
    road(&mut t, "pier", &[(2700, 2950), (3300, 2950)], None);
    let m = build_buildings(&t, &s).unwrap();
    assert!(m.stats.piers > 0, "{:?}", m.stats);
    let dock: Vec<(usize, DVec3)> = m
        .triangle_vertices()
        .enumerate()
        .flat_map(|(i, t)| t.map(|v| (i * 3, v)))
        .filter(|(_, v)| v.material() == BUILDING && v.windows() == 0.0)
        .map(|(i, v)| (i, world_position(&m, &v)))
        .collect();
    assert!(!dock.is_empty() && dock.iter().all(|&(i, _)| i < m.water_first));
    let heights: Vec<f64> = dock.iter().map(|&(_, p)| msl(&s, p)).collect();
    let top = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bottom = heights.iter().copied().fold(f64::INFINITY, f64::min);
    assert!((top - (1.75 + 1.0)).abs() < 1e-2 && bottom < 1.75, "top {top}, bottom {bottom}");
    // Three metres wide, across the line at y 2 950.
    let unit_m = on_tile(key(), 0.0, 2950.0).distance(on_tile(key(), 1.0, 2950.0));
    let ys: Vec<f64> = dock.iter().map(|&(_, p)| xy(&m, p).y).collect();
    let width = (ys.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - ys.iter().copied().fold(f64::INFINITY, f64::min))
        * unit_m;
    assert!((width - 3.0).abs() < 0.1, "{width} m wide");
}

/// A tile's drawn water goes to the water floors for the terrain to hold its ground under: each
/// triangle drawn, at the water's own surface, the sea marked as the sea and its surf left out.
/// The worker hands a built tile's water over as its mesh goes to the pass, and drops it when the
/// tile is no longer wanted.
#[test]
fn a_tiles_drawn_water_goes_to_the_terrains_floors() {
    let s = surface(10.0);
    for (class, level, ocean) in [("lake", 10.0 + 0.25, false), ("ocean", 1.5 + 0.25, true)] {
        let m = build_buildings(&with_water(square(), class), &s).unwrap();
        assert_eq!(m.floors.len(), 2, "{class}: {:?}", m.floors);
        for f in &m.floors {
            assert!(f.ocean == ocean && f.msl.iter().all(|&h| (f64::from(h) - level).abs() < 1e-4), "{f:?}");
            assert!(f.xy.iter().flatten().all(|&c| (2500.0..=3500.0).contains(&c)));
        }
    }
    let floors = vfs_world::WaterFloors::new();
    let link = SceneryLink::with_floors(Arc::new(WorldTerrain::new(s)), Arc::clone(&floors)).unwrap();
    link.want([Arc::new(with_water(square(), "lake"))]).unwrap();
    let _ = await_mesh(&link, |m| !m.floors.is_empty());
    let (u, v) =
        ((f64::from(key().x) + 3000.0 / 4096.0) / 16384.0, (f64::from(key().y) + 3000.0 / 4096.0) / 16384.0);
    let now = Instant::now();
    while floors.hash(key()).is_none() {
        assert!(now.elapsed() < Duration::from_secs(15));
        std::thread::yield_now();
    }
    assert!((floors.hold(u, v, 12.0) - (10.25 - 0.1)).abs() < 1e-4);
    link.want([]).unwrap();
    let now = Instant::now();
    while floors.hash(key()).is_some() {
        assert!(now.elapsed() < Duration::from_secs(15));
        std::thread::yield_now();
    }
    link.shutdown();
}

/// Heights above mean sea level of the water vertices, not the surf's.
fn water_msl(mesh: &BuildingMesh, s: &SurfaceSnapshot) -> Vec<f64> {
    (mesh.water_first..mesh.element_count())
        .filter(|i| mesh.vertices[mesh.indices.at(*i)].material() == WATER)
        .map(|i| {
            let ll = from_ecef(world_position(mesh, &mesh.vertices[mesh.indices.at(i)]).to_array());
            ll.altitude - s.geoid(ll.lat, ll.lon)
        })
        .collect()
}

#[test]
fn water_follows_the_buildings_flat_at_its_level() {
    let s = surface(100.0);
    let m = build_buildings(&with_water(square(), "lake"), &s).unwrap();
    assert_eq!((m.stats.buildings, m.stats.water), (1, 1));
    assert!(
        m.water_first > 0 && m.water_first < m.element_count(),
        "{} of {}",
        m.water_first,
        m.element_count()
    );
    // One run at the end: only water (and the sea's surf) from water_first on, and only there.
    for i in 0..m.element_count() {
        let v = m.vertices[m.indices.at(i)];
        assert_eq!(v.material() == WATER || v.material() == SURF, i >= m.water_first, "element {i}");
        if v.material() == WATER {
            assert!(v.normal()[2].abs() > 0.0 || v.normal() != [0.0; 3]);
        }
    }
    // A lake stands at its shore's height, a quarter metre up.
    assert!(water_msl(&m, &s).iter().all(|h| (h - 100.25).abs() < 0.01), "{:?}", water_msl(&m, &s));

    // The sea stands at high water, 1.5 m over mean sea level, over a sea floor 20 m down and over
    // flats a metre up alike.
    for ground in [-20.0, 1.0] {
        let floor = surface(ground);
        let sea =
            build_buildings(&with_water(decode_tile(key(), "test", &[]).unwrap(), "ocean"), &floor).unwrap();
        assert_eq!((sea.stats.water, sea.water_first), (1, 0));
        let heights = water_msl(&sea, &floor);
        assert!(heights.iter().all(|h| (h - 1.75).abs() < 0.01), "{heights:?} over {ground} m");
    }

    // Without water a tile's mesh is all buildings.
    let dry = build_buildings(&square(), &s).unwrap();
    assert_eq!(dry.water_first, dry.element_count());
}

#[test]
fn rivers_follow_the_ground_where_lakes_lie_flat() {
    // Ground that rises half a metre a post eastwards, across the vector tile.
    let mut s = surface(0.0);
    let heights = (0..TILE_SIZE * TILE_SIZE).map(|i| 100.0 + 0.5 * (i % TILE_SIZE) as f32).collect();
    s.insert_tile(Arc::new(TerrainTile::from_heights(key(), heights).unwrap())).unwrap();
    let course = |class: &str| {
        let mut tile = decode_tile(key(), "test", &[]).unwrap();
        tile.water.push(VectorFeature {
            id: None,
            ordinal: 3,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(500, 1800), (3500, 1800), (3500, 2300), (500, 2300)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some(class.to_owned()), intermittent: None, brunnel: None },
        });
        build_buildings(&tile, &s).unwrap()
    };
    let river = course("river");
    let lake = course("lake");
    assert_eq!((river.stats.water, lake.stats.water), (1, 1));

    // The lake lies flat at its lowest shore, the western one.
    let flat = water_msl(&lake, &s);
    let (lat, lon) = geo(key(), DVec2::new(500.0, 1800.0), 4096);
    let west = s.sample(lat, lon).height_msl;
    assert!(flat.iter().all(|h| (h - (west + 0.25)).abs() < 0.01), "{flat:?} against {west}");

    // The river stands at each vertex a quarter metre over the lowest ground within reach of it:
    // a little under the ground there, as the ground falls westwards.
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for i in river.water_first..river.element_count() {
        let ll = from_ecef(world_position(&river, &river.vertices[river.indices.at(i)]).to_array());
        let h = ll.altitude - s.geoid(ll.lat, ll.lon);
        let ground = s.sample(ll.lat, ll.lon).height_msl;
        assert!(h <= ground + 0.25 + 0.01 && h > ground + 0.25 - 1.5, "{h} over ground at {ground}");
        low = low.min(h);
        high = high.max(h);
    }
    // 3000 of the tile's 4096 units: some 94 m of fall.
    assert!(high - low > 90.0, "the river falls only {:.1} m", high - low);

    // Over the sea floor (the elevation's bathymetry, 10 m down), as where a river meets a
    // harbour, it stands at the sea's level, as the sea does, not sagging to the floor.
    let floor = surface(-10.0);
    let mouth =
        build_buildings(&with_water(decode_tile(key(), "test", &[]).unwrap(), "river"), &floor).unwrap();
    let heights = water_msl(&mouth, &floor);
    assert!(!heights.is_empty() && heights.iter().all(|h| (h - 1.75).abs() < 0.01), "{heights:?}");
}

/// A building shades the ground on the side away from the sun. Seen from straight above, a 60 m
/// tower on the reference ground under a sun 30 degrees up in the east, then in the west: the
/// ground on each side is lit by one sun and shaded under the other. Flat open ground is lit the
/// same by either, so only a cast shadow tells them apart.
#[test]
fn buildings_cast_sun_shadows_on_the_ground() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    // The tower stands on the ellipsoid, where the reference ground is.
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let t = Arc::new(tile(
        ring(&[(1950, 1950), (2150, 1950), (2150, 2150), (1950, 2150)]),
        Vec::new(),
        Some(60.0),
    ));
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([t]).unwrap();
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let ground = DVec3::from(to_ecef(lat, lon, 0.0));
    let frame = |capture: &mut Capture, sun: DVec3| {
        let inputs = FrameInputs {
            eye_ecef: ground + up * 800.0,
            forward: (-up).as_vec3(),
            up: n.as_vec3(),
            fov_y: 50_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        capture.frame(&inputs).unwrap()
    };
    let (rise, set) = (e * 30_f64.to_radians().cos(), -e * 30_f64.to_radians().cos());
    let lift = up * 30_f64.to_radians().sin();
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        frame(&mut capture, rise + lift);
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    let east_sun = frame(&mut capture, rise + lift);
    let west_sun = frame(&mut capture, set + lift);
    // Mean brightness of the ground in a band 20 to 38 pixels (about 60 to 120 m) either side of
    // the tower: inside its shadow, 44 to 148 m out, on the side away from the sun.
    let band = |pixels: &[u8], side: i32| {
        let (cx, cy) = (SIZE.0 as i32 / 2, SIZE.1 as i32 / 2);
        let mut sum = 0.0;
        let mut count = 0.0;
        for y in cy - 10..cy + 10 {
            for x in 20..38 {
                let i = ((y * SIZE.0 as i32 + cx + side * x) * 4) as usize;
                sum += pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>();
                count += 3.0;
            }
        }
        sum / count
    };
    for side in [-1, 1] {
        let (a, b) = (band(&east_sun, side), band(&west_sun, side));
        let (lit, shaded) = (a.max(b), a.min(b));
        assert!(
            lit > 1.6 * shaded + 5.0,
            "side {side}: {a:.1} under the eastern sun, {b:.1} under the western"
        );
    }
    // And the shade swaps sides with the sun.
    assert!((band(&east_sun, -1) < band(&east_sun, 1)) != (band(&west_sun, -1) < band(&west_sun, 1)));
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("shadow-east-sun.png", &east_sun), ("shadow-west-sun.png", &west_sun)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
}

/// Snow lies on roofs, not walls, and rain soaks roofs more than walls: a tower 200 m square and
/// 60 m high seen from 800 m overhead shows its roof whiter under full snow cover, and from the
/// side its wall the same; soaked, its roof darkens and its wall, wet in streaks, by less; with no
/// snow and dry the frames are unchanged byte for byte.
#[test]
fn snow_lies_on_roofs_and_rain_soaks_them_more_than_walls() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (160, 120);
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let ground = DVec3::from(to_ecef(lat, lon, 0.0));
    let sun = (up * 0.7 + e * 0.5 + n * 0.5).normalize().as_vec3();
    // Overhead, and from 400 m east, 30 m up, looking west at the tower's east wall.
    let overhead = FrameInputs {
        eye_ecef: ground + up * 800.0,
        forward: (-up).as_vec3(),
        up: n.as_vec3(),
        fov_y: 30_f32.to_radians(),
        sun,
        exposure: Exposure::Manual(12.0),
        dt: 1.0 / 60.0,
    };
    let beside = FrameInputs {
        eye_ecef: ground + e * 400.0 + up * 30.0,
        forward: (-e).as_vec3(),
        up: up.as_vec3(),
        ..overhead
    };
    // The frames from each view under `snow` and `wet`, or with them never set.
    let frames = |snow: Option<f32>, wet: Option<f32>| -> Option<[Vec<u8>; 2]> {
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        capture.add_reference_ground();
        let s = surface(-surface(0.0).geoid(lat, lon) as f32);
        let t = Arc::new(tile(
            ring(&[(1950, 1950), (2150, 1950), (2150, 2150), (1950, 2150)]),
            Vec::new(),
            Some(60.0),
        ));
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        if let Some(snow) = snow {
            capture.renderer_mut().set_snow_cover(snow);
        }
        if let Some(wet) = wet {
            capture.renderer_mut().set_wetness(wet);
        }
        link.want([t]).unwrap();
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&overhead).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        let mut taken = [Vec::new(), Vec::new()];
        for (i, inputs) in [overhead, beside].iter().enumerate() {
            for _ in 0..8 {
                taken[i] = capture.frame(inputs).unwrap();
            }
        }
        Some(taken)
    };
    // The mean of the middle 40 by 30 pixels: the roof from overhead, the wall from the side.
    let middle = |pixels: &[u8]| {
        let mut sum = 0.0;
        for y in SIZE.1 / 2 - 15..SIZE.1 / 2 + 15 {
            for x in SIZE.0 / 2 - 20..SIZE.0 / 2 + 20 {
                let i = ((y * SIZE.0 + x) * 4) as usize;
                sum += pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
            }
        }
        sum / 1200.0
    };
    let Some(bare) = frames(None, None) else { return };
    assert_eq!(frames(Some(0.0), Some(0.0)).unwrap(), bare, "no snow and dry, no change");
    let snowed = frames(Some(1.0), None).unwrap();
    let (roof, wall) = ((middle(&bare[0]), middle(&snowed[0])), (middle(&bare[1]), middle(&snowed[1])));
    eprintln!("roof {roof:.1?}, wall {wall:.1?} (bare, snowed)");
    assert!(roof.1 > roof.0 + 30.0, "the roof under snow {roof:.1?}");
    assert!((wall.1 - wall.0).abs() < 1.0, "the wall under snow {wall:.1?}");
    let soaked = frames(None, Some(1.0)).unwrap();
    let kept = (middle(&soaked[0]) / roof.0, middle(&soaked[1]) / wall.0);
    eprintln!("luma kept soaked: roof {:.3}, wall {:.3}", kept.0, kept.1);
    assert!(kept.0 > 0.55 && kept.0 < 0.9, "the roof soaked keeps {:.3}", kept.0);
    assert!(kept.1 > kept.0 + 0.05 && kept.1 < 0.99, "the wall soaked keeps {:.3}", kept.1);
}

/// Wind ripples water; calm leaves it a mirror. Two sea tiles side by side, seen from 150 m over
/// their seam looking north: calm, the sea's reflection of the sky barely changes from one pixel to
/// the next; under an 8 m/s wind it changes several times as much. Calm again, the frame is the
/// calm frame, byte for byte. (That ripples meet at the seam is checked on the plane's arithmetic,
/// in `pass`: from pixels, a broken seam looks like any other ripple.)
#[test]
fn wind_ripples_water_and_calm_leaves_it_a_mirror() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    let s = surface(-20.0);
    let sea = |key: TileKey| {
        let mut tile = decode_tile(key, "test", &[]).unwrap();
        tile.water.push(VectorFeature {
            id: None,
            ordinal: 1,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(0, 0), (4096, 0), (4096, 4096), (0, 4096)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        Arc::new(tile)
    };
    let east_key = TileKey { x: key().x + 1, ..key() };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([sea(key()), sea(east_key)]).unwrap();
    // Over the middle of the seam, the tiles' shared edge.
    let (lat, lon) = geo(key(), DVec2::new(4096.0, 2048.0), 4096);
    let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let pitch = 35_f64.to_radians();
    let forward = n * pitch.cos() - up * pitch.sin();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 150.0)),
        forward: forward.as_vec3(),
        up: (up * pitch.cos() + n * pitch.sin()).as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (n * 20_f64.to_radians().cos() + up * 20_f64.to_radians().sin()).as_vec3(),
        exposure: Exposure::Manual(12.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    let calm = loop {
        capture.frame(&inputs).unwrap();
        if link.status().gpu_tiles == 2 {
            break capture.frame(&inputs).unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    };
    capture.renderer_mut().set_surface_wind((n * 8.0).as_vec3());
    let windy = capture.frame(&inputs).unwrap();
    capture.renderer_mut().set_surface_wind(glam::Vec3::ZERO);
    let calm_again = capture.frame(&inputs).unwrap();
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("ripples-calm.png", &calm), ("ripples-wind.png", &windy)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    assert!(calm == calm_again, "calm water changed after the wind");

    // The sea below the horizon: the lower two thirds of the frame.
    let luma = |pixels: &[u8], x: u32, y: u32| {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
    };
    let rows = SIZE.1 / 3..SIZE.1 - 4;
    // Ripples show as change from one pixel to the next across the screen, where the calm sea's
    // reflection of the sky barely changes.
    let texture = |pixels: &[u8]| {
        let steps: Vec<f64> = rows
            .clone()
            .flat_map(|y| (9..SIZE.0 - 8).map(move |x| (x, y)))
            .map(|(x, y)| (luma(pixels, x, y) - luma(pixels, x - 1, y)).abs())
            .collect();
        steps.iter().sum::<f64>() / steps.len() as f64
    };
    let (still, rippled) = (texture(&calm), texture(&windy));
    assert!(rippled > 4.0 * still + 0.5, "{rippled:.2} a pixel under wind against {still:.2} calm");
}

/// Gusts' rougher and calmer patches drift downwind. Four by four sea tiles seen from 2 km up,
/// looking north 55 degrees down with the sun ahead 55 degrees up, so its glint lies at the
/// view's middle, under a 2.5 m/s south wind: every ripple there is under a pixel, so it only roughens
/// the water, and there are no whitecaps at that wind. So the frame changes over time only as the
/// gusts' patches move, which they didn't: 20 s on, the glint's patches have moved.
#[test]
fn gust_patches_drift_downwind() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (128, 96);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    let sea = |key: TileKey| {
        let mut tile = decode_tile(key, "test", &[]).unwrap();
        tile.water.push(VectorFeature {
            id: None,
            ordinal: 1,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(0, 0), (4096, 0), (4096, 4096), (0, 4096)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some("ocean".into()), intermittent: None, brunnel: None },
        });
        Arc::new(tile)
    };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(-20.0)))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    // The eye over the block's south-west quarter, so the view north stays on it.
    let tiles: Vec<_> = (0..4)
        .flat_map(|dx| (0..4).map(move |dy| TileKey { x: key().x - 1 + dx, y: key().y - 2 + dy, ..key() }))
        .collect();
    link.want(tiles.iter().map(|&tile| sea(tile))).unwrap();
    let (lat, lon) = geo(key(), DVec2::new(2048.0, 4096.0), 4096);
    let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let angle = 55_f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 2_000.0)),
        forward: (n * angle.cos() - up * angle.sin()).as_vec3(),
        up: (up * angle.cos() + n * angle.sin()).as_vec3(),
        fov_y: 40_f32.to_radians(),
        sun: (n * angle.cos() + up * angle.sin()).as_vec3(),
        exposure: Exposure::Manual(14.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    loop {
        capture.frame(&inputs).unwrap();
        if link.status().gpu_tiles == tiles.len() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
    }
    capture.renderer_mut().set_surface_wind((n * 2.5).as_vec3());
    // A frame's time step shows in the next frame's clock.
    let now = capture.frame(&FrameInputs { dt: 20.0, ..inputs }).unwrap();
    let later = capture.frame(&inputs).unwrap();
    let changed =
        now.chunks(4).zip(later.chunks(4)).filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 2)).count();
    let total = (SIZE.0 * SIZE.1) as usize;
    eprintln!("{changed} of {total} pixels changed in 20 s");
    assert!(changed * 20 > total, "{changed} of {total} pixels changed in 20 s");
}

/// Windows light up at night. A 16 m block of punched windows seen from 100 m off its east face, at
/// the exposure an eye adapted to the dark reaches: by night its lit panes stand out brighter than
/// the wall; by day, with the sun up, none does, and its glass shows darker than the sunlit wall.
#[test]
fn windows_light_up_at_night() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let t = Arc::new(tile(
        ring(&[(1950, 1950), (2150, 1950), (2150, 2150), (1950, 2150)]),
        Vec::new(),
        Some(16.0),
    ));
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([t]).unwrap();
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 8.0));
    let frame = |capture: &mut Capture, sun: DVec3, exposure: Exposure| {
        let eye = target + e * 100.0;
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure,
            dt: 1.0 / 60.0,
        };
        capture.frame(&inputs).unwrap();
        capture.frame(&inputs).unwrap()
    };
    let night_sun = -up * 0.5 + n;
    let night = Exposure::Manual(0.18 * 8192.0);
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        frame(&mut capture, night_sun, night);
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    let dark = frame(&mut capture, night_sun, night);
    let day = frame(&mut capture, up + e, Exposure::Manual(8.0));
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("windows-night.png", &dark), ("windows-day.png", &day)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    // Panes against the wall: the shares of the wall's middle more than 40 levels brighter and
    // more than 40 darker than its median.
    let panes = |pixels: &[u8]| {
        let mut luma: Vec<f64> = (SIZE.1 * 2 / 5..SIZE.1 * 3 / 5)
            .flat_map(|y| (SIZE.0 * 3 / 8..SIZE.0 * 5 / 8).map(move |x| ((y * SIZE.0 + x) * 4) as usize))
            .map(|i| pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0)
            .collect();
        luma.sort_by(f64::total_cmp);
        let median = luma[luma.len() / 2];
        let share =
            |pick: &dyn Fn(f64) -> bool| luma.iter().filter(|l| pick(**l)).count() as f64 / luma.len() as f64;
        (share(&|l| l > median + 40.0), share(&|l| l < median - 40.0))
    };
    let ((night_lit, _), (day_lit, day_glass)) = (panes(&dark), panes(&day));
    eprintln!(
        "lit panes: {night_lit:.3} of the wall by night, {day_lit:.3} by day; glass by day {day_glass:.3}"
    );
    assert!(night_lit > 0.02, "{night_lit:.3} of the wall lit at night: no lit panes");
    assert!(day_lit < 0.005, "{day_lit:.3} of the wall lit by day");
    assert!(day_glass > 0.1, "{day_glass:.3} of the wall dark glass by day");
}

/// Brick: a block of punched windows in a brick's colour is laid in courses, a bed joint every
/// 67.7 mm, where one in grey is plain masonry. From 12 m off its face, 5 m up, a course spans
/// about three pixels: up the wall the sienna block's masonry changes from row to row several
/// times as much as the grey one's. A house's clapboard, a board every six pixels, about twice.
#[test]
fn brick_and_clapboard_show_close_up() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 360);
    let (lat, lon) = geo(key(), DVec2::new(1100.0, 1060.0 + 27.0), 4096);
    let render = |colour: &str, height: f64, half: i32| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        capture.add_reference_ground();
        let s = surface(-surface(0.0).geoid(lat, lon) as f32);
        let mut t = tile(
            ring(&[
                (1100 - half, 1060 - 2 * half),
                (1100 + half, 1060 - 2 * half),
                (1100 + half, 1060),
                (1100 - half, 1060),
            ]),
            Vec::new(),
            Some(height),
        );
        t.buildings[0].attributes.colour = Some(colour.into());
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        link.want([Arc::new(t)]).unwrap();
        let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
        let up = -d;
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 2.5)),
            forward: n.as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: (up * 0.5 - n * 0.6 + e * 0.4).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        capture.frame(&inputs).unwrap();
        let px = capture.frame(&inputs).unwrap();
        link.shutdown();
        if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
            let dir = std::path::Path::new(&out).join("scenery-captures");
            std::fs::create_dir_all(&dir).unwrap();
            let file = std::fs::File::create(dir.join(format!("cladding-{}.png", &colour[1..]))).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&px).unwrap();
        }
        Some(px)
    };
    // How much the wall changes from one row to the next, over the frame's middle, where the
    // ground floor's masonry is.
    let rows_change = |px: &[u8]| {
        let luma = |x: u32, y: u32| {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            px[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
        };
        let (mut sum, mut n) = (0.0, 0.0);
        for y in SIZE.1 * 2 / 5..SIZE.1 * 3 / 5 {
            for x in SIZE.0 / 4..SIZE.0 * 3 / 4 {
                sum += (luma(x, y + 1) - luma(x, y)).abs();
                n += 1.0;
            }
        }
        sum / n
    };
    // A block 12 m tall, some 53 m wide: punched windows.
    let Some(sienna) = render("#a0522d", 12.0, 60) else { return };
    let grey = render("#8c8c8c", 12.0, 60).unwrap();
    let (brick, plain) = (rows_change(&sienna), rows_change(&grey));
    // A house 7 m to its ridge, 18 by 9 m: sided.
    let house = render("#9a9a90", 7.0, 20).unwrap();
    let boards = rows_change(&house);
    eprintln!(
        "change up the wall from 12 m: sienna block {brick:.2}, grey block {plain:.2}, house {boards:.2}"
    );
    assert!(brick > 2.0 * plain, "no courses: {brick:.2} against {plain:.2}");
    // Without the cladding: sienna 1.00, grey 1.34, the house 1.45; with it 5.4 and 2.4.
    assert!(boards > 1.5 * plain, "no boards: {boards:.2} against {plain:.2}");
}

/// Shopfronts: the street storey of a block of punched windows is glazed from pavement to fascia
/// along some of its stretches, dark glass by day and lit displays at night, and the storey over it
/// keeps its windows. Seen from 250 m off the long south face of a 309 m block, 12 m tall, against
/// the same block on a raised base of 5 cm (a part over a podium, which takes none): by day some
/// stretches of its street storey are darker than the raised block's, at night brighter, and the
/// storey above is the same in both.
#[test]
fn street_storeys_take_shopfronts() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (960, 360);
    // Tile units are some 0.44 m here: the block runs 309 m east and west, 8.8 m deep.
    let (lat, lon) = geo(key(), DVec2::new(2050.0, 2060.0 + 566.0), 4096);
    let render = |raised: bool| -> Option<(Vec<u8>, Vec<u8>)> {
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        capture.add_reference_ground();
        let s = surface(-surface(0.0).geoid(lat, lon) as f32);
        let mut t =
            tile(ring(&[(1700, 2040), (2400, 2040), (2400, 2060), (1700, 2060)]), Vec::new(), Some(12.0));
        t.buildings[0].attributes.colour = Some("#9a8f80".into());
        if raised {
            t.buildings[0].attributes.render_min_height = Some(0.05);
        }
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        link.want([Arc::new(t)]).unwrap();
        let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
        let up = -d;
        let eye = DVec3::from(to_ecef(lat, lon, 3.5));
        let frame = |capture: &mut Capture, sun: DVec3, exposure: Exposure| {
            let inputs = FrameInputs {
                eye_ecef: eye,
                forward: n.as_vec3(),
                up: up.as_vec3(),
                fov_y: 16_f32.to_radians(),
                sun: sun.normalize().as_vec3(),
                exposure,
                dt: 1.0 / 60.0,
            };
            capture.frame(&inputs).unwrap();
            capture.frame(&inputs).unwrap()
        };
        let (day_sun, night_sun) = (up - n, -up * 0.5 + n);
        let night = Exposure::Manual(0.18 * 8192.0);
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            frame(&mut capture, night_sun, night);
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        let day = frame(&mut capture, day_sun, Exposure::Manual(8.0));
        let dark = frame(&mut capture, night_sun, night);
        link.shutdown();
        if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
            let dir = std::path::Path::new(&out).join("scenery-captures");
            std::fs::create_dir_all(&dir).unwrap();
            for (name, pixels) in [("day", &day), ("night", &dark)] {
                let file = std::fs::File::create(dir.join(format!("shops-{raised}-{name}.png"))).unwrap();
                let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
                enc.set_color(png::ColorType::Rgba);
                enc.set_depth(png::BitDepth::Eight);
                enc.write_header().unwrap().write_image_data(pixels).unwrap();
            }
        }
        Some((day, dark))
    };
    let Some((day, night)) = render(false) else { return };
    let (raised_day, raised_night) = render(true).unwrap();
    // Rows by height on the wall, 250 m off at 3.5 m up: some 5.1 pixels a metre, the eye's level
    // at the middle row. The street storey's glass 0.6 to 2.3 m up; the storey over it 3.5 to 6.2.
    let middle = SIZE.1 / 2;
    let (street, over) = (middle + 6..middle + 15, middle - 14..middle);
    let band = |pixels: &[u8], x: u32, rows: std::ops::Range<u32>| {
        let n = f64::from(rows.len() as u32);
        rows.map(|y| {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
        })
        .sum::<f64>()
            / n
    };
    let columns = |a: &[u8], b: &[u8], rows: std::ops::Range<u32>| -> Vec<f64> {
        (0..SIZE.0).map(|x| band(a, x, rows.clone()) - band(b, x, rows.clone())).collect()
    };
    let share = |d: &[f64], pick: &dyn Fn(f64) -> bool| {
        d.iter().filter(|v| pick(**v)).count() as f64 / d.len() as f64
    };
    let (day_street, day_over) =
        (columns(&day, &raised_day, street.clone()), columns(&day, &raised_day, over.clone()));
    let (night_street, night_over) =
        (columns(&night, &raised_night, street), columns(&night, &raised_night, over));
    let darker = share(&day_street, &|v| v < -10.0);
    let brighter = share(&night_street, &|v| v > 10.0);
    let unchanged = |d: &[f64]| d.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    eprintln!(
        "shopfronts: {darker:.2} of the street storey darker by day, {brighter:.2} brighter at night; \
         the storey over changes by {:.1} and {:.1} at most",
        unchanged(&day_over),
        unchanged(&night_over)
    );
    // Some stretches are shops and some not, about half; the storey over them is the same.
    assert!((0.15..0.85).contains(&darker), "{darker:.2} of the street storey darker by day");
    assert!((0.15..0.85).contains(&brighter), "{brighter:.2} of the street storey brighter at night");
    // At night the lit shops' bloom reaches a level or two up into it. The raised block's floors
    // light as the other's: a building's floors go by its hash, which leaves out whether it is
    // raised.
    assert!(unchanged(&day_over) <= 2.0 && unchanged(&night_over) <= 4.0);
}

#[test]
fn exclusion_polygon_validates_inputs_and_handles_all_overlap_cases() {
    let k = key();
    let p = |x: f64, y: f64| geo(k, DVec2::new(x, y), 4096);

    assert!(ExclusionPolygon::new(vec![p(0.0, 0.0), p(10.0, 0.0)]).is_err());
    assert!(ExclusionPolygon::new(vec![p(0.0, 0.0), p(10.0, 0.0), p(20.0, 0.0)]).is_err());
    assert!(ExclusionPolygon::new(vec![(f64::NAN, 0.0), (0.1, 0.0), (0.0, 0.1)]).is_err());
    assert!(ExclusionPolygon::new(vec![(2.0, 0.0), (0.1, 0.0), (0.0, 0.1)]).is_err());
    assert!(ExclusionPolygon::new(vec![(0.0, 4.0), (0.1, 0.0), (0.0, 0.1)]).is_err());

    // Closing duplicate vertex is stripped automatically.
    let closed_ring =
        vec![p(1000.0, 1000.0), p(2000.0, 1000.0), p(2000.0, 2000.0), p(1000.0, 2000.0), p(1000.0, 1000.0)];
    let mask = ExclusionPolygon::new(closed_ring).unwrap();
    assert_eq!(mask.ring().len(), 4);

    // 1. Building completely inside mask.
    let inside = [p(1200.0, 1200.0), p(1800.0, 1200.0), p(1800.0, 1800.0), p(1200.0, 1800.0)];
    assert!(mask.intersects_polygon(&inside, &[]));

    // 2. Mask completely inside building.
    let enclosing = [p(500.0, 500.0), p(2500.0, 500.0), p(2500.0, 2500.0), p(500.0, 2500.0)];
    assert!(mask.intersects_polygon(&enclosing, &[]));

    // 3. Cross (+) overlap where NO vertex of either polygon lies inside the other.
    let horizontal = ExclusionPolygon::new(vec![
        p(1000.0, 1400.0),
        p(2000.0, 1400.0),
        p(2000.0, 1600.0),
        p(1000.0, 1600.0),
    ])
    .unwrap();
    let vertical = [p(1400.0, 1000.0), p(1600.0, 1000.0), p(1600.0, 2000.0), p(1400.0, 2000.0)];
    assert!(horizontal.intersects_polygon(&vertical, &[]));

    // 4. Disjoint building is untouched.
    let outside = [p(2200.0, 1000.0), p(2600.0, 1000.0), p(2600.0, 2000.0), p(2200.0, 2000.0)];
    assert!(!mask.intersects_polygon(&outside, &[]));

    // 5. Mask strictly inside a courtyard hole does NOT intersect the solid building ring.
    let hole = vec![p(800.0, 800.0), p(2200.0, 800.0), p(2200.0, 2200.0), p(800.0, 2200.0)];
    assert!(!mask.intersects_polygon(&enclosing, &[hole]));

    // 6. Antimeridian-straddling exclusion polygon overlaps a building crossing +-PI.
    let e_lon = std::f64::consts::PI - 0.002;
    let b_lon = std::f64::consts::PI - 0.001;
    let dl_mask =
        ExclusionPolygon::new(vec![(0.10, e_lon), (0.10, -e_lon), (0.11, -e_lon), (0.11, e_lon)]).unwrap();
    let dl_bldg = [(0.102, b_lon), (0.102, -b_lon), (0.108, -b_lon), (0.108, b_lon)];
    assert!(dl_mask.intersects_polygon(&dl_bldg, &[]));
}

#[test]
fn build_buildings_with_exclusions_suppresses_overlapping_buildings_and_keeps_neighbours_and_water() {
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    let add_bldg = |t: &mut VectorTile, id: u64, pts: &[(i32, i32)]| {
        t.buildings.push(VectorFeature {
            id: Some(id),
            ordinal: id as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: ring(pts), holes: Vec::new() }]),
            attributes: Building { render_height: Some(10.0), ..Building::default() },
        });
    };
    // Building 1: strictly inside exclusion [900..1500, 900..1500].
    add_bldg(&mut t, 1, &[(1000, 1000), (1400, 1000), (1400, 1400), (1000, 1400)]);
    // Building 2: partially crosses eastern edge of exclusion.
    add_bldg(&mut t, 2, &[(1450, 1100), (1800, 1100), (1800, 1300), (1450, 1300)]);
    // Building 3: completely outside exclusion.
    add_bldg(&mut t, 3, &[(2400, 2400), (2800, 2400), (2800, 2800), (2400, 2800)]);
    // Water polygon directly inside exclusion: must NOT be excluded.
    t.water.push(VectorFeature {
        id: Some(99),
        ordinal: 1,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(950, 950), (1450, 950), (1450, 1450), (950, 1450)]),
            holes: Vec::new(),
        }]),
        attributes: Water::default(),
    });

    let p = |x: f64, y: f64| geo(key(), DVec2::new(x, y), 4096);
    let mask =
        ExclusionPolygon::new(vec![p(900.0, 900.0), p(1500.0, 900.0), p(1500.0, 1500.0), p(900.0, 1500.0)])
            .unwrap();

    let unmasked = build_buildings(&t, &s).unwrap();
    assert_eq!(unmasked.stats.buildings, 3);
    assert_eq!(unmasked.stats.excluded, 0);
    assert_eq!(unmasked.stats.water, 1);

    let masked = build_buildings_with_exclusions(&t, &s, &[mask]).unwrap();
    assert_eq!(masked.stats.buildings, 1);
    assert_eq!(masked.stats.excluded, 2);
    assert_eq!(masked.stats.water, 1);
    assert_eq!(masked.parts.len(), 1);
    assert_eq!(masked.parts[0].feature_id, Some(3));
    assert!(masked.water_first < masked.element_count());
}

#[test]
fn exclusion_decision_agrees_across_adjacent_tile_seams() {
    let s = surface(100.0);
    let left_key = key();
    let right_key = TileKey { z: left_key.z, x: left_key.x + 1, y: left_key.y };

    // A single building spanning from x=3900 in left_key to x=200 in right_key.
    let mut left_tile = decode_tile(left_key, "test", &[]).unwrap();
    left_tile.buildings.push(VectorFeature {
        id: Some(7),
        ordinal: 1,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(3900, 1500), (4296, 1500), (4296, 1800), (3900, 1800)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(12.0), ..Building::default() },
    });
    let mut right_tile = decode_tile(right_key, "test", &[]).unwrap();
    right_tile.buildings.push(VectorFeature {
        id: Some(7),
        ordinal: 1,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(-196, 1500), (200, 1500), (200, 1800), (-196, 1800)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(12.0), ..Building::default() },
    });

    // Exclusion lies strictly in right_key's portion of the building (x=50..180 in right_key).
    let pr = |x: f64, y: f64| geo(right_key, DVec2::new(x, y), 4096);
    let mask =
        ExclusionPolygon::new(vec![pr(50.0, 1550.0), pr(180.0, 1550.0), pr(180.0, 1750.0), pr(50.0, 1750.0)])
            .unwrap();

    let left_mesh = build_buildings_with_exclusions(&left_tile, &s, std::slice::from_ref(&mask)).unwrap();
    let right_mesh = build_buildings_with_exclusions(&right_tile, &s, &[mask]).unwrap();
    assert_eq!(left_mesh.stats.buildings, 0);
    assert_eq!(left_mesh.stats.excluded, 1);
    assert_eq!(right_mesh.stats.buildings, 0);
    assert_eq!(right_mesh.stats.excluded, 1);
}

#[test]
fn scenery_link_set_exclusions_rebuilds_resident_tile_and_clears_when_removed() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    let Some(mut capture) = Capture::for_test(64, 64) else {
        return;
    };
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    for (id, pts) in [
        (1_u64, [(1000, 1000), (1400, 1000), (1400, 1400), (1000, 1400)]),
        (2_u64, [(2400, 2400), (2800, 2400), (2800, 2800), (2400, 2800)]),
    ] {
        t.buildings.push(VectorFeature {
            id: Some(id),
            ordinal: id as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior: ring(&pts), holes: Vec::new() }]),
            attributes: Building { render_height: Some(15.0), ..Building::default() },
        });
    }
    let tile_arc = Arc::new(t);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::clone(&tile_arc)]).unwrap();

    let [_, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 110.0));
    let inputs = FrameInputs {
        eye_ecef: target + e * 300.0 + up * 100.0,
        forward: (-e * 300.0 - up * 100.0).normalize().as_vec3(),
        up: up.as_vec3(),
        fov_y: 45_f32.to_radians(),
        sun: up.as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let wait_for = |capture: &mut Capture, cond: &dyn Fn(&SceneryStatus) -> bool| {
        let start = Instant::now();
        loop {
            capture.frame(&inputs).unwrap();
            let st = link.status();
            if cond(&st) {
                return st;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "timed out waiting on status: {st:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    // 1. No exclusions -> both buildings resident.
    wait_for(&mut capture, &|st| st.gpu_tiles == 1 && st.buildings == 2);

    // 2. Exclude building 1 -> rebuilt resident tile holds only building 2.
    let p = |x: f64, y: f64| geo(key(), DVec2::new(x, y), 4096);
    let mask1 =
        ExclusionPolygon::new(vec![p(900.0, 900.0), p(1500.0, 900.0), p(1500.0, 1500.0), p(900.0, 1500.0)])
            .unwrap();
    link.set_exclusions(vec![mask1.clone()]).unwrap();
    wait_for(&mut capture, &|st| st.gpu_tiles == 1 && st.buildings == 1);

    // 3. Exclude both buildings -> empty mesh drops the resident tile cleanly.
    let mask2 = ExclusionPolygon::new(vec![
        p(2300.0, 2300.0),
        p(2900.0, 2300.0),
        p(2900.0, 2900.0),
        p(2300.0, 2900.0),
    ])
    .unwrap();
    link.set_exclusions(vec![mask1, mask2]).unwrap();
    wait_for(&mut capture, &|st| st.gpu_tiles == 0 && st.buildings == 0 && st.pending == 0);

    // 4. Clearing exclusions restores both buildings.
    link.set_exclusions(Vec::new()).unwrap();
    wait_for(&mut capture, &|st| st.gpu_tiles == 1 && st.buildings == 2);
}

/// Adds a `class` line through `points` to `tile`'s transportation.
fn road(tile: &mut VectorTile, class: &str, points: &[(i32, i32)], brunnel: Option<&str>) {
    let attributes =
        Transportation { class: Some(class.into()), brunnel: brunnel.map(Into::into), ..Default::default() };
    line(tile, attributes, points);
}
/// Adds a line through `points` with `attributes` to `tile`'s transportation.
fn line(tile: &mut VectorTile, attributes: Transportation, points: &[(i32, i32)]) {
    tile.transportation.push(VectorFeature {
        id: Some(tile.transportation.len() as u64 + 100),
        ordinal: tile.transportation.len() as u32,
        extent: 4096,
        geometry: Geometry::Lines(vec![ring(points)]),
        attributes,
    });
}
/// Adds a row of small houses, 20 units square, every 40 units from `x0` to `x1` with their south
/// side on `y`.
fn houses(tile: &mut VectorTile, x0: i32, x1: i32, y: i32) {
    for x in (x0..=x1).step_by(40) {
        tile.buildings.push(VectorFeature {
            id: None,
            ordinal: tile.buildings.len() as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(x, y), (x, y + 20), (x + 20, y + 20), (x + 20, y)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(6.0), ..Building::default() },
        });
    }
}
fn lamp_feet(mesh: &BuildingMesh) -> Vec<DVec3> {
    mesh.lamps.iter().map(|l| mesh.centre + DVec3::from_array(l.foot.map(f64::from))).collect()
}
/// The point `(x, y)` of tile `key` on the ellipsoid.
fn on_tile(key: TileKey, x: f64, y: f64) -> DVec3 {
    let (lat, lon) = geo(key, DVec2::new(x, y), 4096);
    DVec3::from(to_ecef(lat, lon, 0.0))
}

/// The pass gives the renderer its resident tiles' streetlamps' light going up, at their feet, and
/// a new set with a new serial when a tile leaves.
#[test]
fn the_pass_sends_up_its_resident_streetlamps_light() {
    use vfs_render::{Capture, FrameView, GeometryPass};
    let Some(capture) = Capture::for_test(64, 64) else {
        return;
    };
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    road(&mut t, "minor", &[(-100, 2048), (4196, 2048)], None);
    houses(&mut t, 1000, 1920, 2100);
    let expected = build_buildings(&t, &s).unwrap();
    assert!(expected.lamps.len() >= 6);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    let mut capture = capture;
    let layout = capture.renderer_mut().view_layout().clone();
    let mut pass = Buildings::new(capture.gpu(), &layout, Arc::clone(&link));
    let view = FrameView {
        eye_ecef: crate::mesh::tile_centre(key()),
        view_proj: glam::Mat4::IDENTITY,
        sun_ecef: glam::Vec3::Z,
        frame: 0,
        viewport: (64, 64),
        output: (64, 64),
        fov_y: 1.0,
        cascades: None,
        dt: 1.0 / 60.0,
    };
    let (empty, none) = pass.uplight().unwrap();
    assert!(none.is_empty());
    link.want([Arc::new(t)]).unwrap();
    let start = Instant::now();
    while pass.resident_keys() != vec![key()] {
        pass.prepare(capture.gpu(), &view);
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    let (serial, lamps) = pass.uplight().unwrap();
    assert_ne!(serial, empty);
    assert_eq!(lamps.len(), expected.lamps.len());
    for (up, foot) in lamps.iter().zip(lamp_feet(&expected)) {
        assert!(up.ecef.distance(foot) < 0.01, "{} m from its foot", up.ecef.distance(foot));
        assert!(up.lumens[0] > 1000.0, "{:?}", up.lumens);
    }
    // Unchanged, the same set.
    pass.prepare(capture.gpu(), &view);
    assert_eq!(pass.uplight().unwrap().0, serial);
    link.want([]).unwrap();
    pass.prepare(capture.gpu(), &view);
    let (gone, after) = pass.uplight().unwrap();
    assert!(gone != serial && after.is_empty());
    link.shutdown();
}

#[test]
fn streetlamps_line_built_up_streets_and_leave_rural_roads_dark() {
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    // A street through a row of houses, running on into open country both ways, and a road with
    // no houses near it at all.
    road(&mut t, "minor", &[(-100, 2048), (4196, 2048)], None);
    houses(&mut t, 1000, 1920, 2100);
    road(&mut t, "minor", &[(-100, 3500), (4196, 3500)], None);
    let m = build_buildings(&t, &s).unwrap();
    let stats = m.lamp_stats;
    // The houses run some 415 m along the street: about 7 lamps, 60 m apart; the rest of the two
    // roads, about 3.6 km, stays dark.
    assert!(
        stats.lamps >= 6 && stats.rural >= 50 && !stats.limited && stats.missing_surface == 0,
        "{stats:?}"
    );
    let feet = lamp_feet(&m);
    // Each stands 8 m over the ground beside the street, 5 m off its line on one side, among
    // the houses (100 m reach and the houses' own spread).
    let street = |x: f64| on_tile(key(), x, 2048.0);
    let (west, east) = (street(0.0), street(4096.0));
    let along = (east - west).normalize();
    let houses_from = (street(1000.0) - west).dot(along);
    let houses_to = (street(1940.0) - west).dot(along);
    let mut places: Vec<f64> = Vec::new();
    for (lamp, foot) in m.lamps.iter().zip(&feet) {
        let ll = from_ecef(foot.to_array());
        let ground = s.sample(ll.lat, ll.lon).height_ellipsoid;
        assert!((ll.altitude - ground).abs() < 0.01, "foot {} m against ground {ground} m", ll.altitude);
        assert_eq!(lamp.height, 8.0);
        let x = (*foot - west).dot(along);
        assert!(
            x > houses_from - 110.0 && x < houses_to + 110.0,
            "a lamp {x:.0} m along, houses {houses_from:.0} to {houses_to:.0}"
        );
        let up = foot.normalize();
        let off = (*foot - west - along * x).reject_from(up).length();
        assert!((off - 5.0).abs() < 0.3, "{off:.2} m off the street's line");
        places.push(x);
    }
    // All on one side, and none by the empty road.
    let side = |foot: &DVec3| (*foot - west).dot(along.cross(foot.normalize())).signum();
    assert!(feet.iter().all(|f| side(f) == side(&feet[0])));
    // One every 60 m, to within the grid's scale across its band.
    places.sort_by(f64::total_cmp);
    for pair in places.windows(2) {
        let gap = pair[1] - pair[0];
        assert!((gap - 60.0).abs() < 0.6, "lamps {gap:.2} m apart");
    }
    assert_eq!(places.len(), stats.lamps);
}

#[test]
fn neighbouring_tiles_light_a_street_across_their_seam_evenly() {
    let s = surface(100.0);
    let west_key = key();
    let east_key = TileKey { x: key().x + 1, ..key() };
    // Each tile's piece of one street, reaching into the other's buffer, with houses on both
    // sides of the seam.
    let mut west = decode_tile(west_key, "test", &[]).unwrap();
    road(&mut west, "secondary", &[(3000, 2048), (4196, 2048)], None);
    houses(&mut west, 3000, 4180, 2100);
    houses(&mut west, -60 + 4096, 4196, 2100);
    let mut east = decode_tile(east_key, "test", &[]).unwrap();
    road(&mut east, "secondary", &[(-100, 2048), (1100, 2048)], None);
    houses(&mut east, -100, 1100, 2100);
    let a = build_buildings(&west, &s).unwrap();
    let b = build_buildings(&east, &s).unwrap();
    assert!(a.lamp_stats.lamps > 5 && b.lamp_stats.lamps > 5, "{:?} {:?}", a.lamp_stats, b.lamp_stats);
    let (start, end) = (on_tile(west_key, 3000.0, 2048.0), on_tile(east_key, 1100.0, 2048.0));
    let along = (end - start).normalize();
    let mut places: Vec<f64> =
        lamp_feet(&a).iter().chain(&lamp_feet(&b)).map(|f| (*f - start).dot(along)).collect();
    places.sort_by(f64::total_cmp);
    // 45 m apart all the way, across the seam too: neither tile repeats the other's lamp nor
    // leaves a gap.
    for pair in places.windows(2) {
        let gap = pair[1] - pair[0];
        assert!((gap - 45.0).abs() < 0.5, "lamps {gap:.2} m apart at {:.0} m", pair[0]);
    }
    // A main road's lamps alternate sides.
    let sides: Vec<f64> =
        lamp_feet(&a).iter().map(|f| (*f - start).dot(along.cross(f.normalize())).signum()).collect();
    assert!(sides.windows(2).all(|w| w[0] != w[1]), "{sides:?}");
}

/// Adds a river from `(x0, y0)` to `(x1, y1)` to `tile`'s water.
fn river(tile: &mut VectorTile, (x0, y0): (i32, i32), (x1, y1): (i32, i32)) {
    tile.water.push(VectorFeature {
        id: None,
        ordinal: tile.water.len() as u32,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(x0, y0), (x0, y1), (x1, y1), (x1, y0)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("river".into()), intermittent: None, brunnel: None },
    });
}
/// A point's height over mean sea level on `s`.
fn msl(s: &SurfaceSnapshot, p: DVec3) -> f64 {
    let ll = from_ecef(p.to_array());
    ll.altitude - s.geoid(ll.lat, ll.lon)
}

/// A bridge over a river stands `BRIDGE_CLEARANCE_M` over it, ramps up to that from the ground at
/// its ends no steeper than `BRIDGE_GRADE`, and has a deck under its road: a slab with the
/// buildings, ahead of the water, with no windows. Its lamps stand on the deck.
#[test]
fn a_bridge_stands_clear_of_the_river_it_crosses() {
    use crate::roads::{BRIDGE_CLEARANCE_M, BRIDGE_GRADE, DECK_DEPTH_M, DECK_LIFT_M};
    let s = surface(10.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    river(&mut t, (-64, 1900), (4160, 2200));
    road(&mut t, "primary", &[(2048, 1000), (2048, 3100)], Some("bridge"));
    houses(&mut t, 1800, 2300, 1870);
    houses(&mut t, 1800, 2300, 2210);
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!((m.road_stats.bridges, m.road_stats.missing_surface), (1, 0), "{:?}", m.road_stats);
    assert!(m.stats.water >= 1 && m.stats.decks > 0, "{:?}", m.stats);
    let world = |p: [f32; 3]| m.centre + DVec3::from_array(p.map(f64::from));
    let deck: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.bridge()).collect();
    assert!(deck.len() > 10 && deck.iter().all(|r| r.rank() == 6 && r.half == 6.5));
    for r in &deck {
        let (a, b) = (world(r.start), world(r.end));
        // The grade is reckoned in Web Mercator's metres, a few tenths of a percent off the
        // ellipsoid's north and south.
        let rise = (msl(&s, b) - msl(&s, a)).abs();
        assert!(rise <= BRIDGE_GRADE * 1.01 * a.distance(b), "{rise} m over {} m", a.distance(b));
        for p in [a, b] {
            let y = xy(&m, p).y;
            let h = msl(&s, p);
            if (1900.0..=2200.0).contains(&y) {
                assert!(h >= 10.0 + BRIDGE_CLEARANCE_M - 1e-3, "{h} m over the river at {y}");
            }
            assert!(h >= 10.0 + DECK_LIFT_M - 1e-3, "{h} m at {y}");
        }
    }
    for end in [world(deck[0].start), world(deck.last().unwrap().end)] {
        assert!((msl(&s, end) - 10.0 - DECK_LIFT_M).abs() < 1e-3, "an end at {} m", msl(&s, end));
    }
    // The deck: no windows, ahead of the water, its top under the road and its slab under that.
    let slab: Vec<(usize, f64, f64)> = m
        .triangle_vertices()
        .enumerate()
        .flat_map(|(i, t)| t.map(|v| (i * 3, v)))
        .filter(|(_, v)| v.material() == BUILDING && v.windows() == 0.0)
        .map(|(i, v)| {
            let p = world_position(&m, &v);
            (i, xy(&m, p).y, msl(&s, p))
        })
        .collect();
    assert!(!slab.is_empty() && slab.iter().all(|&(i, ..)| i < m.water_first));
    let over: Vec<f64> =
        slab.iter().filter(|(_, y, _)| (1950.0..2150.0).contains(y)).map(|&(.., h)| h).collect();
    let top = 10.0 + BRIDGE_CLEARANCE_M;
    assert!(
        over.iter().any(|&h| (h - top).abs() < 1e-2)
            && over.iter().any(|&h| (h - top + DECK_DEPTH_M).abs() < 1e-2)
    );
    assert!(over.iter().all(|&h| h >= top - DECK_DEPTH_M - 1e-2), "{over:?}");
    // The lamps over the river stand on the deck.
    let feet: Vec<(f64, f64)> = lamp_feet(&m).into_iter().map(|f| (xy(&m, f).y, msl(&s, f))).collect();
    let on_deck: Vec<f64> =
        feet.iter().filter(|(y, _)| (1950.0..2150.0).contains(y)).map(|&(_, h)| h).collect();
    assert!(!on_deck.is_empty() && on_deck.iter().all(|&h| h >= top - 1e-3), "{feet:?}");
}

/// A tile whose buildings leave room for only some of its bridges' decks keeps all it built: the
/// decks stop where the triangles run out, counted as limited, and the buildings and the bridges'
/// roads stay (Antigravity's review: the first version let the limit fail the whole tile). The
/// buildings leave 8 192 triangles, so it takes 40 bridges.
#[test]
fn a_deck_past_the_tiles_triangles_stops_without_losing_the_tile() {
    let s = surface(10.0);
    let tower = |t: &mut VectorTile| {
        let exterior = (0..34)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 34.0;
                // 16 units round, some 160 m²: too small for roof dressing, which a tile full of
                // towers would have no room for.
                Point { x: 500 + (16.0 * a.cos()).round() as i32, y: 500 - (16.0 * a.sin()).round() as i32 }
            })
            .collect();
        t.buildings.push(VectorFeature {
            id: None,
            ordinal: t.buildings.len() as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior, holes: Vec::new() }]),
            attributes: Building { render_height: Some(30.0), ..Building::default() },
        });
    };
    let mut one = decode_tile(key(), "test", &[]).unwrap();
    tower(&mut one);
    let each = build_buildings(&one, &s).unwrap().triangles();
    let towers = (MAX_TILE_TRIANGLES - 8_192) / each;
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    for _ in 0..towers {
        tower(&mut t);
    }
    // A river 2 000 units wide, some 900 m: a deck over it takes some 400 triangles.
    river(&mut t, (-64, 1000), (4160, 3000));
    for i in 0..40 {
        road(&mut t, "primary", &[(100 + 100 * i, 200), (100 + 100 * i, 3900)], Some("bridge"));
    }
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.stats.buildings, towers);
    assert!(m.stats.decks > 0 && m.stats.limited >= 1, "{:?}", m.stats);
    assert!(
        m.triangles() <= MAX_TILE_TRIANGLES && m.triangles() > MAX_TILE_TRIANGLES - 60,
        "{}",
        m.triangles()
    );
    assert_eq!(m.road_stats.bridges, 40, "{:?}", m.road_stats);
    assert!(m.roads.iter().any(|r| r.bridge()));
}

/// A bridge crossing from one tile into the next, its river past the first's 64 units of buffer,
/// rises in the first tile towards the river in the second; each tile works its deck out from both
/// tiles' bridges, so the two meet at one height on the edge between them. The first depends on
/// the ground under the second's bridge (as on its own, by the edge its samples end on), and names
/// the second as the neighbour it looked to.
#[test]
fn two_tiles_find_one_deck_where_a_bridge_crosses_between_them() {
    let s = surface(10.0);
    let east = TileKey { x: key().x + 1, ..key() };
    let mut west_tile = decode_tile(key(), "test", &[]).unwrap();
    road(&mut west_tile, "primary", &[(3500, 2048), (4160, 2048)], Some("bridge"));
    let mut east_tile = decode_tile(east, "test", &[]).unwrap();
    river(&mut east_tile, (300, -64), (800, 4160));
    road(&mut east_tile, "primary", &[(-64, 2048), (1200, 2048)], Some("bridge"));
    let west = build_scenery(&west_tile, &[&east_tile], &s, &[]).unwrap();
    let alone = build_scenery(&west_tile, &[], &s, &[]).unwrap();
    let east_mesh = build_scenery(&east_tile, &[&west_tile], &s, &[]).unwrap();
    assert_eq!(west.neighbours, vec![east]);
    let edge = |m: &BuildingMesh, x: f64| -> DVec3 {
        let ends = m.roads.iter().flat_map(|r| [r.start, r.end]);
        let p = ends.map(|p| m.centre + DVec3::from_array(p.map(f64::from)));
        p.min_by(|a, b| (xy(m, *a).x - x).abs().total_cmp(&(xy(m, *b).x - x).abs())).unwrap()
    };
    let (w, e, a) = (edge(&west, 4096.0), edge(&east_mesh, 0.0), edge(&alone, 4096.0));
    assert!(w.distance(e) < 0.01, "{} m apart", w.distance(e));
    assert!((xy(&west, w).x - 4096.0).abs() < 1e-3);
    assert!(msl(&s, w) > msl(&s, a) + 0.4, "{} m with its neighbour, {} m alone", msl(&s, w), msl(&s, a));
    let changed = {
        let mut changed = s.clone();
        changed
            .insert_tile(Arc::new(TerrainTile::from_heights(east, vec![0.0; TILE_SIZE * TILE_SIZE]).unwrap()))
            .unwrap();
        changed
    };
    assert!(west.stamp.outdated(&changed));
}

/// A tile whose bridge reaches towards a neighbour not there yet is built again when it arrives,
/// with its deck worked out from both; the neighbour, finding the tile there, is built once.
#[test]
fn a_tile_is_built_again_when_the_neighbour_its_bridge_reaches_arrives() {
    let s = surface(10.0);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s.clone()))).unwrap();
    let east = TileKey { x: key().x + 1, ..key() };
    let mut west_tile = decode_tile(key(), "test", &[]).unwrap();
    road(&mut west_tile, "primary", &[(3500, 2048), (4160, 2048)], Some("bridge"));
    let mut east_tile = decode_tile(east, "test", &[]).unwrap();
    river(&mut east_tile, (300, -64), (800, 4160));
    road(&mut east_tile, "primary", &[(-64, 2048), (1200, 2048)], Some("bridge"));
    let (west_tile, east_tile) = (Arc::new(west_tile), Arc::new(east_tile));
    let edge = |m: &BuildingMesh| {
        let ends = m
            .roads
            .iter()
            .flat_map(|r| [r.start, r.end])
            .map(|p| m.centre + DVec3::from_array(p.map(f64::from)));
        msl(&s, ends.max_by(|a, b| xy(m, *a).x.total_cmp(&xy(m, *b).x)).unwrap())
    };
    link.want([Arc::clone(&west_tile)]).unwrap();
    let first = await_mesh(&link, |m| m.key == key());
    assert!((edge(&first) - 10.2).abs() < 1e-3, "{}", edge(&first));
    link.want([Arc::clone(&west_tile), Arc::clone(&east_tile)]).unwrap();
    let again = await_mesh(&link, |m| m.key == key());
    assert!(edge(&again) > 10.6, "{}", edge(&again));
    let now = Instant::now();
    while link.status().pending > 0 {
        assert!(now.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        let _ = link.poll();
        std::thread::yield_now();
    }
    assert_eq!(link.status().builds, 3, "{:?}", link.status());
    link.shutdown();
}

/// Beside an apron a building of the height nobody mapped is raised and dressed as a hangar, or as a
/// terminal where it has a gate, and the same building 60 m off is left as it was.
#[test]
fn airport_buildings_are_raised_and_dressed_and_others_are_left_alone() {
    let s = surface(10.0);
    let build = |y: i32, gate: bool| {
        // 100 by 40 m at Logan.
        let at = [(1000, y), (1227, y), (1227, y + 91), (1000, y + 91)];
        let mut t = tile(ring(&at), Vec::new(), Some(5.0));
        let mut way = |class: &str, geometry| {
            t.aeroways.push(VectorFeature {
                id: None,
                ordinal: 0,
                extent: 4096,
                geometry,
                attributes: vfs_world::vector::Aeroway { class: Some(class.into()), reference: None },
            });
        };
        let apron = ring(&[(900, 2000), (1400, 2000), (1400, 2500), (900, 2500)]);
        way("apron", Geometry::Polygons(vec![Polygon { exterior: apron, holes: Vec::new() }]));
        if gate {
            way("gate", Geometry::Points(vec![Point { x: 1100, y: 2010 }]));
        }
        let m = build_buildings(&t, &s).unwrap();
        (m.parts[0].height, m.vertices[0].facade(), (m.vertices[0].windows() * 63.0).round() as u8)
    };
    let (height, facade, windows) = build(1900, false);
    assert!((height - (4.0 + 0.12 * 4000_f64.sqrt())).abs() < 0.05, "{height}");
    assert_eq!((facade, windows), (crate::mesh::SPARSE, 0));
    assert_eq!(build(1900, true), (12.0, crate::mesh::CURTAIN, 63));
    // 60 m off the apron, 136 units: a low building as before, its windows a house's.
    let (height, facade, windows) = build(1773, true);
    assert_eq!((height, facade, windows), (5.0, crate::mesh::SPARSE, 13));
}

/// The two halves of a hangar over a tile's edge stand as tall as the whole's footprint says, not each
/// as its own does.
#[test]
fn a_hangar_over_a_tiles_edge_looks_the_same_on_both_sides() {
    let s = surface(10.0);
    let half = |key: TileKey, at: [(i32, i32); 4]| {
        let mut t = tile(ring(&at), Vec::new(), Some(5.0));
        t.key = key;
        t
    };
    let mut here = half(key(), [(3896, 1000), (4160, 1000), (4160, 1200), (3896, 1200)]);
    let east = TileKey { x: key().x + 1, ..key() };
    let mut next = half(east, [(-64, 1000), (600, 1000), (600, 1200), (-64, 1200)]);
    next.aeroways.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(620, 900), (900, 900), (900, 1300), (620, 1300)]),
            holes: Vec::new(),
        }]),
        attributes: vfs_world::vector::Aeroway { class: Some("apron".into()), reference: None },
    });
    let height = |a: &VectorTile, b: &VectorTile| {
        build_scenery(a, &[b], &s, &[]).unwrap().parts.iter().map(|p| p.height).collect::<Vec<_>>()
    };
    // Its walls' and its roof's colours, whatever number each tile gives its half.
    let mut looks = std::collections::BTreeSet::new();
    for (mine, theirs) in (0..24).map(|i| (i, 100 - 3 * i)) {
        (here.buildings[0].id, next.buildings[0].id) = (Some(mine), Some(theirs));
        let colours = |a: &VectorTile, b: &VectorTile| {
            let m = build_scenery(a, &[b], &s, &[]).unwrap();
            let of = |up: bool| {
                let zenith = m.centre.normalize().as_vec3();
                let faces =
                    m.vertices.iter().filter(|v| (glam::Vec3::from(v.normal()).dot(zenith) > 0.5) == up);
                faces.map(|v| v.albedo().map(f32::to_bits)).collect::<std::collections::BTreeSet<_>>()
            };
            [of(false), of(true)]
        };
        let (a, b) = (colours(&here, &next), colours(&next, &here));
        assert!(a[0] == b[0] && !a[1].is_disjoint(&b[1]), "{mine} and {theirs}: {a:?} {b:?}");
        looks.insert(a);
    }
    assert!(looks.len() > 6, "{} looks", looks.len());
    // 800 by 200 units at 0.441 m, 31 100 m², so 18 m, the tallest; by its own 7 800 m² the half here
    // would stand 14.6 m tall.
    let (a, b) = (height(&here, &next), height(&next, &here));
    assert!(a.len() == 1 && b.len() == 1 && (a[0] - b[0]).abs() < 0.01 && a[0] > 17.9, "{a:?} {b:?}");
}

/// The looks of a tile's only building: whether its roof is pitched, its walls' colour, windows and
/// facade, and its roof's colours, all by the bit.
fn looks(m: &BuildingMesh) -> (usize, [BTreeSet<[u32; 4]>; 2]) {
    let zenith = m.centre.normalize().as_vec3();
    let of = |up: bool| {
        let faces = m.vertices.iter().filter(|v| (glam::Vec3::from(v.normal()).dot(zenith) > 0.5) == up);
        faces.map(|v| [v.albedo()[0], v.albedo()[1], v.albedo()[2], v.windows()].map(f32::to_bits)).collect()
    };
    (m.stats.pitched, [of(false), of(true)])
}

/// The two halves of a building over a tile's edge look alike, whatever number and place each tile gives
/// its half: houses over each edge and over a corner, and blocks with one corner near the edges or none.
#[test]
fn a_building_over_a_tiles_edge_looks_the_same_on_both_sides() {
    let s = surface(10.0);
    let built = |key: TileKey, by: [i32; 2], corners: [(i32, i32); 4], id: u64, height: f64| {
        // Cut off 64 units past the tile's edges, as the map's own tiles are.
        let at = corners.map(|(x, y)| ((x - by[0]).clamp(-64, 4160), (y - by[1]).clamp(-64, 4160)));
        let mut t = tile(ring(&at), Vec::new(), Some(height));
        (t.key, t.buildings[0].id) = (key, Some(id));
        let number = crate::mesh::cut_seed(key, &ring(&at), 4096).unwrap();
        (number, looks(&build_scenery(&t, &[], &s, &[]).unwrap()))
    };
    let beside = |x: u32, y: u32| TileKey { x: key().x + x, y: key().y + y, ..key() };
    let square = |x: i32, y: i32, w: i32, h: i32| [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    // Its first corner, how far each of the 24 lies from the last, its sides and its height.
    for (name, tiles, at, step, size, height) in [
        ("east", &[[0, 0], [1, 0]][..], [4080, 500], [0, 90], [40, 24], 6.0),
        ("south", &[[0, 0], [0, 1]], [500, 4085], [90, 0], [24, 40], 6.0),
        ("corner", &[[0, 0], [1, 0], [0, 1], [1, 1]], [4070, 4083], [1, 0], [40, 24], 6.0),
        ("block", &[[0, 0], [1, 0]], [3990, 500], [0, 90], [220, 60], 30.0),
        ("block south", &[[0, 0], [0, 1]], [500, 3990], [90, 0], [60, 220], 30.0),
        // One of its corners alone is near both edges. The others are near one, or past what's cut off.
        ("block at a corner", &[[0, 0], [1, 0], [0, 1], [1, 1]], [4010, 4070], [1, 0], [100, 90], 30.0),
    ] {
        let mut seen = BTreeSet::new();
        for i in 0..24 {
            let drawn: Vec<_> = tiles
                .iter()
                .enumerate()
                .map(|(n, &[x, y])| {
                    let by = [4096 * x as i32, 4096 * y as i32];
                    let whole = square(at[0] + i * step[0], at[1] + i * step[1], size[0], size[1]);
                    built(beside(x, y), by, whole, 1003 * n as u64 + 7 * i as u64, height)
                })
                .collect();
            let (number, whole) = &drawn[0];
            for (other, half) in &drawn[1..] {
                assert_eq!((number, whole.0), (other, half.0), "{name} {i}");
                for (a, b) in whole.1.iter().zip(&half.1) {
                    assert!(!a.is_disjoint(b), "{name} {i}: {a:?} {b:?}");
                }
            }
            seen.insert(whole.1.clone());
        }
        assert!(seen.len() > 5, "{name}: {} looks", seen.len());
    }
}

/// A building that no edge cuts goes by its feature's number, and not by its place.
#[test]
fn a_building_within_its_tile_keeps_its_looks() {
    let ring = |x: i32| ring(&[(x, 1000), (x + 40, 1000), (x + 40, 1024), (x, 1024)]);
    let seed = |x: i32| crate::mesh::cut_seed(key(), &ring(x), 4096);
    assert_eq!([0, 1, 2000, 4055].map(seed), [None; 4]);
    assert!([-1, -39, 4056, 4095].map(seed).iter().all(Option::is_some));
    // The map's east edge is its west one, for a house by its corner and for a block by its cut's middle.
    let last = TileKey { z: 14, x: (1 << 14) - 1, y: 5000 };
    let over = crate::mesh::cut_seed(last, &ring(4080), 4096);
    assert_eq!(over, crate::mesh::cut_seed(TileKey { x: 0, ..last }, &ring(-16), 4096));
    let block = |west: i32, east: i32| self::ring(&[(west, 500), (east, 500), (east, 560), (west, 560)]);
    let over = crate::mesh::cut_seed(last, &block(3990, 4160), 4096);
    assert_eq!(over, crate::mesh::cut_seed(TileKey { x: 0, ..last }, &block(-64, 114), 4096));
}

/// A tile is built again when a neighbour with an apron arrives, as its buildings may be the airport's
/// (airside.rs), and not when one without does: a city would be built over and over as it streams in.
#[test]
fn a_tile_is_built_again_when_a_neighbour_with_an_apron_arrives() {
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(10.0)))).unwrap();
    let built = |link: &SceneryLink| {
        let now = Instant::now();
        while link.status().pending > 0 {
            assert!(now.elapsed() < Duration::from_secs(15), "{:?}", link.status());
            let _ = link.poll();
            std::thread::yield_now();
        }
        link.status().builds
    };
    // 40 m square, its wall 9 m from the tile's eastern edge.
    let shed = tile(ring(&[(3985, 1000), (4076, 1000), (4076, 1091), (3985, 1091)]), Vec::new(), Some(9.0));
    let shed = Arc::new(shed);
    let beside = |east: i32, class: &str| {
        let next = TileKey { x: (key().x as i32 + east) as u32, ..key() };
        let mut next = decode_tile(next, "test", &[]).unwrap();
        next.aeroways.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(10, 900), (400, 900), (400, 1200), (10, 1200)]),
                holes: Vec::new(),
            }]),
            attributes: vfs_world::vector::Aeroway { class: Some(class.into()), reference: None },
        });
        Arc::new(next)
    };
    link.want([Arc::clone(&shed)]).unwrap();
    let first = await_mesh(&link, |m| m.key == key());
    assert_eq!((built(&link), first.vertices[0].facade()), (1, crate::mesh::PUNCHED));
    let west = beside(-1, "taxiway");
    link.want([Arc::clone(&shed), Arc::clone(&west)]).unwrap();
    await_mesh(&link, |m| m.key == west.key);
    assert_eq!(built(&link), 2, "a neighbour without an apron");
    let east = beside(1, "apron");
    link.want([Arc::clone(&shed), west, east]).unwrap();
    let again = await_mesh(&link, |m| m.key == key());
    assert_eq!((again.vertices[0].facade(), again.vertices[0].windows()), (crate::mesh::SPARSE, 0.0));
    assert_eq!(built(&link), 4, "the apron's tile, and this one again");
    // Another apron, over the western edge and far from it, doesn't change what it is.
    let farther = beside(-1, "apron");
    let east = beside(1, "apron");
    link.want([Arc::clone(&shed), Arc::clone(&farther), Arc::clone(&east)]).unwrap();
    assert_eq!(built(&link), 6, "the two that are new, and no more");
    // A neighbour nobody wants any more is let go of, though this tile was judged beside it.
    let gone = Arc::downgrade(&farther);
    drop(farther);
    link.want([shed, east]).unwrap();
    let now = Instant::now();
    while gone.upgrade().is_some() {
        assert!(now.elapsed() < Duration::from_secs(15), "a neighbour kept");
        let _ = link.poll();
        std::thread::yield_now();
    }
    assert_eq!(built(&link), 6);
    link.shutdown();
}

/// The end of a long shed in this tile, 33 by 12 m with the strip past the edge, would have a house's
/// pitched roof by itself. Beside an apron it's flat, like the rest of it over the edge.
#[test]
fn no_airport_building_gets_a_pitched_roof() {
    let s = surface(10.0);
    let mut here =
        tile(ring(&[(4085, 1000), (4160, 1000), (4160, 1027), (4085, 1027)]), Vec::new(), Some(5.0));
    let mut next = tile(ring(&[(-11, 1000), (147, 1000), (147, 1027), (-11, 1027)]), Vec::new(), Some(5.0));
    next.key = TileKey { x: key().x + 1, ..key() };
    let pitched = |a: &VectorTile, b: &VectorTile| {
        let m = build_scenery(a, &[b], &s, &[]).unwrap();
        (m.airside.len(), m.stats.pitched)
    };
    assert_eq!([pitched(&here, &next), pitched(&next, &here)], [(0, 1), (0, 0)]);
    let apron = ring(&[(3700, 900), (4080, 900), (4080, 1200), (3700, 1200)]);
    here.aeroways.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon { exterior: apron, holes: Vec::new() }]),
        attributes: vfs_world::vector::Aeroway { class: Some("apron".into()), reference: None },
    });
    assert_eq!([pitched(&here, &next), pitched(&next, &here)], [(1, 0); 2]);
}

/// The tile with the apron is built again when a neighbour without one brings the rest of its building:
/// 10 m of a hangar beside the apron and 60 m over the edge, or a terminal by the gate over there.
#[test]
fn an_aprons_own_tile_is_built_again_when_the_rest_of_its_building_arrives() {
    let way = |t: &mut VectorTile, class: &str, geometry| {
        let attributes = vfs_world::vector::Aeroway { class: Some(class.into()), reference: None };
        t.aeroways.push(VectorFeature { id: None, ordinal: 0, extent: 4096, geometry, attributes });
    };
    for (gate, dressed) in [(false, 4.0 + 0.12 * 2800_f64.sqrt()), (true, 12.0)] {
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(10.0)))).unwrap();
        // 0.441 m a unit: 40 m tall on the map, 23 units of it here and 136 there.
        let mut here =
            tile(ring(&[(4073, 1000), (4160, 1000), (4160, 1091), (4073, 1091)]), Vec::new(), Some(5.0));
        let apron = ring(&[(3700, 900), (4060, 900), (4060, 1200), (3700, 1200)]);
        way(&mut here, "apron", Geometry::Polygons(vec![Polygon { exterior: apron, holes: Vec::new() }]));
        let mut there =
            tile(ring(&[(-64, 1000), (136, 1000), (136, 1091), (-64, 1091)]), Vec::new(), Some(5.0));
        there.key = TileKey { x: key().x + 1, ..key() };
        if gate {
            way(&mut there, "gate", Geometry::Points(vec![Point { x: 150, y: 1040 }]));
        }
        let (here, there) = (Arc::new(here), Arc::new(there));
        link.want([Arc::clone(&here)]).unwrap();
        let alone = await_mesh(&link, |m| m.key == key());
        assert_eq!(alone.parts[0].height, 5.0, "10 m by itself is a shed");
        link.want([here, Arc::clone(&there)]).unwrap();
        let mut heights = BTreeMap::new();
        while heights.len() < 2 {
            let m = await_mesh(&link, |_| true);
            heights.insert(m.key, m.parts[0].height);
        }
        for height in heights.values() {
            assert!((height - dressed).abs() < 0.05, "gate {gate}: {heights:?}, not {dressed}");
        }
        link.shutdown();
    }
}

#[test]
fn only_lit_road_classes_get_lamps_and_tunnels_stay_dark() {
    let s = surface(100.0);
    for (class, brunnel, spacing) in [
        ("motorway", None, Some(70.0)),
        ("trunk", Some("bridge"), Some(70.0)),
        ("primary", None, Some(45.0)),
        ("tertiary", None, Some(50.0)),
        ("minor", Some("tunnel"), None),
        ("service", None, None),
        ("track", None, None),
        ("path", None, None),
        ("rail", None, None),
    ] {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        road(&mut t, class, &[(1000, 2048), (3000, 2048)], brunnel);
        houses(&mut t, 1000, 3000, 2100);
        let m = build_buildings(&t, &s).unwrap();
        match spacing {
            None => assert!(m.lamps.is_empty(), "{class} {brunnel:?}: {:?}", m.lamp_stats),
            Some(spacing) => {
                // About 880 m of lit street.
                let expected = 2000.0 * 0.4413 / spacing;
                let n = m.lamps.len() as f64;
                assert!((n - expected).abs() <= 1.5, "{class}: {n} lamps, about {expected:.1} expected");
            }
        }
    }
    // A car park's aisles are lit, 40 m apart; driveways aren't.
    for (service, spacing) in [("parking_aisle", Some(40.0)), ("driveway", None), ("alley", None)] {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        let attributes = Transportation {
            class: Some("service".into()),
            service: Some(service.into()),
            ..Default::default()
        };
        line(&mut t, attributes, &[(1000, 2048), (3000, 2048)]);
        houses(&mut t, 1000, 3000, 2100);
        let m = build_buildings(&t, &s).unwrap();
        let n = m.lamps.len() as f64;
        match spacing {
            None => assert_eq!(n, 0.0, "{service}"),
            Some(spacing) => {
                let expected = 2000.0 * 0.4413 / spacing;
                assert!((n - expected).abs() <= 1.5, "{service}: {n} lamps, about {expected:.1} expected");
            }
        }
    }
}

#[test]
fn streetlamps_wait_for_the_ground_under_them() {
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    road(&mut t, "minor", &[(1000, 2048), (3000, 2048)], None);
    houses(&mut t, 1000, 3000, 2100);
    let mut missing = s.clone();
    missing.remove_tile(TileKey::new(0, 0, 0).unwrap());
    let m = build_buildings(&t, &missing).unwrap();
    assert!(m.lamps.is_empty() && m.lamp_stats.missing_surface > 10, "{:?}", m.lamp_stats);
    assert!(m.stamp.outdated(&s));
    let m = build_buildings(&t, &s).unwrap();
    assert!(m.lamp_stats.lamps > 10);
    // The bounds hold the lamps and the pools of their light.
    for foot in lamp_feet(&m) {
        assert!(foot.distance(m.bounds.0) + vfs_render::POOL_REACH * 8.0 <= m.bounds.1 + 1e-6);
    }
}

/// Roads lie on the ground as segments of their paved width and markings by class: a two-way
/// primary road across the tile, cut at its edges into pieces of at most `ROAD_STEP_M` that join
/// end to end along it, on the ground, their dashes measured from where the road starts off the
/// tile; a one-way tertiary road against its line's way, lanes marked; a track and an unpaved
/// street as dirt; a trail as a strip of earth and a footway of concrete, drawn first; a railway on
/// its ballast with sleepers and rails, drawn last. A bridge over dry ground lies just over it, on
/// its deck, after the ground's roads of its class; tunnels and steps get none, and nor do the
/// pieces of a road inside an airport's exclusion mask.
#[test]
fn roads_lie_on_the_ground_by_class() {
    use crate::roads::{
        MARKINGS_DOUBLE, MARKINGS_LANES, MARKINGS_NONE, MARKINGS_RAIL, MATERIAL_BALLAST, MATERIAL_CONCRETE,
    };
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    road(&mut t, "primary", &[(-500, 2048), (4600, 2048)], None);
    line(
        &mut t,
        Transportation { class: Some("tertiary".into()), oneway: -1, ..Default::default() },
        &[(1000, 1000), (1000, 1600)],
    );
    road(&mut t, "track", &[(2000, 1000), (2400, 1000)], None);
    line(
        &mut t,
        Transportation { class: Some("minor".into()), surface: Some("unpaved".into()), ..Default::default() },
        &[(3000, 1000), (3400, 1000)],
    );
    road(&mut t, "primary", &[(1000, 3000), (2000, 3000)], Some("bridge"));
    road(&mut t, "secondary", &[(1000, 3200), (2000, 3200)], Some("tunnel"));
    road(&mut t, "path", &[(1000, 3400), (2000, 3400)], None);
    road(&mut t, "rail", &[(1000, 3600), (2000, 3600)], None);
    let path = |t: &mut VectorTile, subclass: &str, y: i32| {
        let attributes = Transportation {
            class: Some("path".into()),
            subclass: Some(subclass.into()),
            ..Default::default()
        };
        line(t, attributes, &[(1000, y), (2000, y)]);
    };
    path(&mut t, "footway", 3800);
    path(&mut t, "steps", 3900);
    let m = build_buildings(&t, &s).unwrap();
    let stats = &m.road_stats;
    assert_eq!((stats.brunnels, stats.bridges, stats.excluded, stats.missing_surface), (1, 1, 0, 0));
    assert!(m.roads.windows(2).all(|w| (w[0].rank(), w[0].bridge()) <= (w[1].rank(), w[1].bridge())));
    let world = |p: [f32; 3]| m.centre + DVec3::from_array(p.map(f64::from));
    let bridge: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.bridge()).collect();
    assert!(!bridge.is_empty() && bridge.iter().all(|r| r.rank() == 6));
    for p in bridge.iter().flat_map(|r| [r.start, r.end]) {
        let ll = from_ecef(world(p).to_array());
        assert!((ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0 - crate::roads::DECK_LIFT_M).abs() < 0.01);
    }
    assert_eq!(m.stats.decks, 0, "a deck on dry ground stays under it");
    let primary: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.rank() == 6 && !r.bridge()).collect();
    let unit_m = primary.iter().map(|r| world(r.start).distance(world(r.end))).sum::<f64>() / 4096.0;
    assert!((0.40..0.48).contains(&unit_m), "{unit_m} m a unit");
    assert_eq!(primary.len(), (4096.0 * unit_m / crate::ROAD_STEP_M).ceil() as usize);
    assert!(primary.iter().all(|r| r.half == 6.5 && r.markings() == MARKINGS_DOUBLE && !r.unpaved()));
    assert!((xy(&m, world(primary[0].start)) - DVec2::new(0.0, 2048.0)).length() < 0.05);
    assert!((xy(&m, world(primary.last().unwrap().end)) - DVec2::new(4096.0, 2048.0)).length() < 0.05);
    assert!((f64::from(primary[0].along) - 500.0 * unit_m).abs() < 0.5, "{}", primary[0].along);
    for w in primary.windows(2) {
        assert_eq!(w[0].end, w[1].start);
        let step = world(w[0].start).distance(world(w[0].end));
        assert!(step <= crate::ROAD_STEP_M + 1e-6);
        assert!((f64::from(w[1].along - w[0].along) - step).abs() < 0.05);
    }
    for r in &primary {
        for p in [r.start, r.end] {
            let ll = from_ecef(world(p).to_array());
            assert!((ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0).abs() < 0.01);
        }
    }
    let tertiary: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.rank() == 4).collect();
    assert!(!tertiary.is_empty());
    assert!(tertiary.iter().all(|r| r.half == 3.0 && r.markings() == MARKINGS_LANES && r.reversed()));
    // The track, the unpaved street and the trail.
    for (rank, half) in [(1, 1.5), (3, 3.75), (0, 0.75)] {
        let dirt: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.rank() == rank && r.unpaved()).collect();
        assert!(!dirt.is_empty());
        assert!(dirt.iter().all(|r| r.half == half && r.markings() == MARKINGS_NONE), "rank {rank}");
    }
    let footway: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.material() == MATERIAL_CONCRETE).collect();
    assert!(!footway.is_empty() && footway.iter().all(|r| r.rank() == 0 && r.half == 1.0 && !r.unpaved()));
    let rail: Vec<&RoadSegment> = m.roads.iter().filter(|r| r.rank() == 9).collect();
    assert!(!rail.is_empty());
    assert!(
        rail.iter()
            .all(|r| r.half == 1.7 && r.markings() == MARKINGS_RAIL && r.material() == MATERIAL_BALLAST)
    );
    assert!(m.roads.iter().rev().take(rail.len()).all(|r| r.rank() == 9), "rail last");
    assert_eq!(m.road_stats.segments, m.roads.len());
    // The tunnel's secondary road and the steps lie nowhere.
    assert_eq!(m.roads.iter().filter(|r| r.rank() == 5).count(), 0);
    assert_eq!(
        m.roads.len(),
        primary.len()
            + bridge.len()
            + tertiary.len()
            + m.roads.iter().filter(|r| r.unpaved()).count()
            + footway.len()
            + rail.len()
    );
    // A mask over part of the primary road leaves the pieces inside it out, and only those.
    let p = |x: f64, y: f64| geo(key(), DVec2::new(x, y), 4096);
    let mask = ExclusionPolygon::new(vec![
        p(1500.0, 1900.0),
        p(2500.0, 1900.0),
        p(2500.0, 2200.0),
        p(1500.0, 2200.0),
    ])
    .unwrap();
    let masked = build_buildings_with_exclusions(&t, &s, std::slice::from_ref(&mask)).unwrap();
    let kept = masked.roads.iter().filter(|r| r.rank() == 6 && !r.bridge()).count();
    assert!(masked.road_stats.excluded > 10 && kept + masked.road_stats.excluded == primary.len());
    for r in masked.roads.iter() {
        let middle = (world(r.start) + world(r.end)) / 2.0;
        let ll = from_ecef(middle.to_array());
        assert!(!mask.contains(ll.lat, ll.lon));
    }
}

/// A road lies on the ground the terrain draws as a decal: a two-way secondary road over the
/// reference ground, from 20 m up and 35 m off, changes the ground under it to asphalt with yellow
/// centre lines, while a pond it crosses (water asks for a mirror) and the ground beside it stay
/// as they were without it; a railway beside it lies on its ballast. In the rain the asphalt
/// darkens.
#[test]
fn roads_lie_on_the_ground_as_asphalt_with_markings_but_not_on_water() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::new(2150.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    // The pond, and the road across it or none: different generations, so each replaces the
    // other at once.
    let scene = |generation: &str, road_too: bool| {
        let mut t = decode_tile(key(), generation, &[]).unwrap();
        t.water.push(VectorFeature {
            id: None,
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2150, 1990), (2350, 1990), (2350, 2110), (2150, 2110)]),
                holes: Vec::new(),
            }]),
            attributes: Water { class: Some("lake".into()), intermittent: None, brunnel: None },
        });
        if road_too {
            road(&mut t, "secondary", &[(1500, 2048), (2600, 2048)], None);
            road(&mut t, "rail", &[(1500, 2020), (2140, 2020)], None);
        }
        Arc::new(t)
    };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 0.0));
    let eye = target - n * 35.0 + up * 20.0;
    let forward = (target - eye).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up + e * 0.5).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let show = |capture: &mut Capture, tile: Arc<VectorTile>| {
        link.want([tile]).unwrap();
        let start = Instant::now();
        loop {
            let pixels = capture.frame(&inputs).unwrap();
            if link.status().gpu_tiles == 1 {
                capture.frame(&inputs).unwrap();
                return capture.frame(&inputs).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
            drop(pixels);
        }
    };
    let with = show(&mut capture, scene("road", true));
    // And in the rain.
    capture.renderer_mut().set_wetness(1.0);
    let wet = show(&mut capture, scene("road", true));
    capture.renderer_mut().set_wetness(0.0);
    let without = show(&mut capture, scene("pond", false));
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("road.png", &with), ("road-none.png", &without)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    // Where a ground point at tile units `x`, `y` falls in the frame.
    let right = forward.cross(up).normalize();
    let above = right.cross(forward);
    let focal = f64::from(SIZE.1) / 2.0 / (25_f64.to_radians()).tan();
    let pixel = |x: f64, y: f64| {
        let (lat, lon) = geo(key(), DVec2::new(x, y), 4096);
        let rel = DVec3::from(to_ecef(lat, lon, 0.0)) - eye;
        let z = rel.dot(forward);
        let (px, py) = (
            f64::from(SIZE.0) / 2.0 + rel.dot(right) / z * focal,
            f64::from(SIZE.1) / 2.0 - rel.dot(above) / z * focal,
        );
        assert!((2.0..f64::from(SIZE.0) - 3.0).contains(&px) && (2.0..f64::from(SIZE.1) - 3.0).contains(&py));
        (px.round() as u32, py.round() as u32)
    };
    let rgb = |pixels: &[u8], (x, y): (u32, u32)| {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        [0, 1, 2].map(|c| f64::from(pixels[i + c]))
    };
    let luma = |c: [f64; 3]| c.iter().sum::<f64>() / 3.0;
    // Around a point, the largest change between the frames.
    let change = |x: f64, y: f64| {
        let (px, py) = pixel(x, y);
        (py - 2..=py + 2)
            .flat_map(|y| (px - 2..=px + 2).map(move |x| (x, y)))
            .map(|p| (luma(rgb(&with, p)) - luma(rgb(&without, p))).abs())
            .fold(0.0, f64::max)
    };
    // On the road beside the pond, the ground has changed; on the pond, on the road's line, and
    // on the ground 14 m off the road, it hasn't.
    let (asphalt, pond, beside) = (change(2135.0, 2056.0), change(2170.0, 2048.0), change(2140.0, 2080.0));
    // And a railway's ballast 12 m north of it.
    let ballast = change(2110.0, 2020.0);
    eprintln!(
        "road: asphalt changed {asphalt:.1} levels, ballast {ballast:.1}, pond {pond:.1}, beside {beside:.1}"
    );
    assert!(asphalt > 5.0 && ballast > 3.0 && pond <= 1.0 && beside <= 1.0);
    // Yellow centre lines: pixels 20 levels yellower (red over blue) with the road than without.
    let yellow = |pixels: &[u8], p| {
        let [r, _, b] = rgb(pixels, p);
        r - b
    };
    let lines = (0..SIZE.1)
        .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .filter(|p| yellow(&with, *p) > yellow(&without, *p) + 20.0)
        .count();
    eprintln!("road: {lines} yellow pixels");
    assert!(lines > 50, "{lines} yellow pixels");
    // Wet, the asphalt is darker and the ground beside it isn't.
    let at = |pixels: &[u8], x: f64, y: f64| luma(rgb(pixels, pixel(x, y)));
    let (dry, rained) = (at(&with, 2135.0, 2056.0), at(&wet, 2135.0, 2056.0));
    eprintln!("road: asphalt {dry:.1} dry, {rained:.1} wet");
    assert!(rained < dry - 5.0);
    assert!((at(&wet, 2140.0, 2080.0) - at(&with, 2140.0, 2080.0)).abs() <= 1.0);
}

/// A wet road mirrors the sky: from 1.5 m up, looking along a secondary road, the road 30 to 60 m
/// ahead is brighter in the rain than dry, its darker albedo outshone by the sky it reflects at a
/// grazing angle, while the ground beside it is the same but for the bloom.
#[test]
fn wet_roads_mirror_the_sky_at_a_grazing_view() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let at = |x: f64, y: f64, h: f64| {
        let (lat, lon) = geo(key(), DVec2::new(x, y), 4096);
        DVec3::from(to_ecef(lat, lon, h))
    };
    let (lat, lon) = geo(key(), DVec2::new(1560.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = decode_tile(key(), "wet", &[]).unwrap();
    road(&mut t, "secondary", &[(1500, 2048), (2600, 2048)], None);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [_, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let eye = at(1560.0, 2052.0, 1.5);
    let forward = (at(1760.0, 2052.0, 0.0) - eye).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 40_f32.to_radians(),
        sun: (up * 0.7 - e * 0.7).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    capture.frame(&inputs).unwrap();
    let dry = capture.frame(&inputs).unwrap();
    capture.renderer_mut().set_wetness(1.0);
    capture.frame(&inputs).unwrap();
    let wet = capture.frame(&inputs).unwrap();
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("road-dry.png", &dry), ("road-wet.png", &wet)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    // The mean brightness over a few pixels about where a ground point falls in the frame.
    let right = forward.cross(up).normalize();
    let above = right.cross(forward);
    let focal = f64::from(SIZE.1) / 2.0 / (20_f64.to_radians()).tan();
    let mean = |pixels: &[u8], x: f64, y: f64| {
        let rel = at(x, y, 0.0) - eye;
        let z = rel.dot(forward);
        let (px, py) = (
            (f64::from(SIZE.0) / 2.0 + rel.dot(right) / z * focal).round() as i64,
            (f64::from(SIZE.1) / 2.0 - rel.dot(above) / z * focal).round() as i64,
        );
        assert!((1..i64::from(SIZE.0) - 1).contains(&px) && (1..i64::from(SIZE.1) - 1).contains(&py));
        let mut sum = 0.0;
        for (x, y) in [(px, py), (px - 1, py), (px + 1, py)] {
            let i = ((y * i64::from(SIZE.0) + x) * 4) as usize;
            sum += pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
        }
        sum / 3.0
    };
    // 30 to 60 m ahead on the road's line (0.44 m a unit), and beside it, 7 m off.
    for ahead in [70.0, 100.0, 135.0] {
        let (dry_road, wet_road) = (mean(&dry, 1560.0 + ahead, 2048.0), mean(&wet, 1560.0 + ahead, 2048.0));
        let (dry_grass, wet_grass) = (mean(&dry, 1560.0 + ahead, 2032.0), mean(&wet, 1560.0 + ahead, 2032.0));
        eprintln!(
            "wet road {ahead} units ahead: {dry_road:.1} dry, {wet_road:.1} wet; beside {dry_grass:.1}, {wet_grass:.1}"
        );
        assert!(wet_road > dry_road + 5.0, "{ahead}: {dry_road:.1} dry, {wet_road:.1} wet");
        // Within the glow the brighter road blooms onto it.
        assert!((wet_grass - dry_grass).abs() <= 2.0);
    }
}

/// A street ending on a main road in a built-up place gets a crosswalk across its mouth: one,
/// across the street, as long as it is wide, set back from the main road's edge by a metre and
/// half its own width, drawn last, and a stop line before it across the lane coming to the
/// junction. Without the houses around, none; a dead end, none.
#[test]
fn crosswalks_cross_a_streets_mouth_on_a_main_road_in_town() {
    use crate::roads::{
        CROSSWALK_M, CROSSWALK_SETBACK_M, MARKINGS_CROSSWALK, MARKINGS_STOP, STOP_GAP_M, STOP_LINE_M,
    };
    let s = surface(100.0);
    let junction = |built_up: bool| {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        road(&mut t, "primary", &[(1000, 2048), (3000, 2048)], None);
        road(&mut t, "minor", &[(2000, 2048), (2000, 1500)], None);
        if built_up {
            houses(&mut t, 1700, 2300, 1900);
            houses(&mut t, 1700, 2300, 2100);
        }
        build_buildings(&t, &s).unwrap()
    };
    let rural = junction(false);
    assert_eq!(
        (rural.road_stats.crosswalks, rural.road_stats.rural_junctions, rural.road_stats.stop_lines),
        (0, 1, 0)
    );
    let m = junction(true);
    assert_eq!((m.road_stats.crosswalks, m.road_stats.stop_lines), (1, 1), "{:?}", m.road_stats);
    let walk = m.roads.iter().find(|r| r.markings() == MARKINGS_CROSSWALK).unwrap();
    assert_eq!((walk.markings(), walk.half), (MARKINGS_CROSSWALK, (CROSSWALK_M / 2.0) as f32));
    let world = |p: [f32; 3]| m.centre + DVec3::from_array(p.map(f64::from));
    let (a, b) = (xy(&m, world(walk.start)), xy(&m, world(walk.end)));
    let unit_m = world(walk.start).distance(world(walk.end)) / a.distance(b);
    // Across the street (north-south), its width long, 6.5 m + 1 m + 1.5 m north of the junction.
    assert!((a.y - b.y).abs() < 0.01, "{a} {b}");
    assert!((a.distance(b) * unit_m - 7.5).abs() < 0.05);
    let back = (2048.0 - (a.y + b.y) / 2.0) * unit_m;
    assert!((back - (6.5 + CROSSWALK_SETBACK_M + CROSSWALK_M / 2.0)).abs() < 0.05, "{back:.2} m back");
    assert!(((a.x + b.x) / 2.0 - 2000.0).abs() < 0.01);
    // The stop line: across the street's west half, the lane coming south to the junction
    // (traffic keeps right), 1.2 m before the crosswalk.
    let stop = m.roads.iter().find(|r| r.markings() == MARKINGS_STOP).unwrap();
    assert_eq!(stop.half, (STOP_LINE_M / 2.0) as f32);
    let (c, d) = (xy(&m, world(stop.start)), xy(&m, world(stop.end)));
    let (west, east) = (c.x.min(d.x), c.x.max(d.x));
    assert!((east - 2000.0).abs() < 0.01 && ((2000.0 - west) * unit_m - 3.75).abs() < 0.05, "{c} {d}");
    let behind = (2048.0 - (c.y + d.y) / 2.0) * unit_m;
    let expected = 6.5 + CROSSWALK_SETBACK_M + CROSSWALK_M + STOP_GAP_M + STOP_LINE_M / 2.0;
    assert!((behind - expected).abs() < 0.05, "{behind:.2} m back");

    // A main road mapped in two ways, one ending where the next begins, isn't a junction; a
    // street whose first piece is short and bends gets its crosswalk on its own line.
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    road(&mut t, "primary", &[(1000, 2048), (2000, 2048)], None);
    road(&mut t, "primary", &[(2000, 2048), (3000, 2048)], None);
    road(&mut t, "minor", &[(2400, 2048), (2400, 2040), (2420, 2000), (2420, 1500)], None);
    houses(&mut t, 1700, 2600, 1900);
    houses(&mut t, 1700, 2600, 2100);
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.road_stats.crosswalks, 1, "{:?}", m.road_stats);
    let walk = m.roads.iter().find(|r| r.markings() == MARKINGS_CROSSWALK).unwrap();
    let world = |p: [f32; 3]| m.centre + DVec3::from_array(p.map(f64::from));
    let middle = (xy(&m, world(walk.start)) + xy(&m, world(walk.end))) / 2.0;
    // 9 m (20.4 units) along the street from its end: past its 8-unit first piece, on its second.
    let second = (DVec2::new(2420.0, 2000.0) - DVec2::new(2400.0, 2040.0)).normalize();
    let expected = DVec2::new(2400.0, 2040.0) + second * (9.0 / unit_m - 8.0);
    assert!(middle.distance(expected) < 0.1, "{middle} against {expected}");

    // A street mapped as one way right across a main road has a mouth on each side.
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    road(&mut t, "primary", &[(1000, 2048), (3000, 2048)], None);
    road(&mut t, "minor", &[(2000, 2600), (2000, 1500)], None);
    houses(&mut t, 1700, 2300, 1900);
    houses(&mut t, 1700, 2300, 2150);
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!((m.road_stats.crosswalks, m.road_stats.stop_lines), (2, 2), "{:?}", m.road_stats);
    let world = |p: [f32; 3]| m.centre + DVec3::from_array(p.map(f64::from));
    let mut sides: Vec<f64> = m
        .roads
        .iter()
        .filter(|r| r.markings() == MARKINGS_CROSSWALK)
        .map(|r| (xy(&m, world(r.start)).y + xy(&m, world(r.end)).y) / 2.0 - 2048.0)
        .collect();
    sides.sort_by(f64::total_cmp);
    assert!(sides[0] < -15.0 && sides[1] > 15.0, "{sides:?}");
}

/// A crosswalk shows: a side street meeting a main road among houses, seen from 15 m over its
/// mouth, has white bars across it that the same junction with no houses around (so no
/// crosswalk) lacks.
#[test]
fn crosswalks_show_as_white_bars() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::new(2000.0, 2028.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    // The houses stand off the junction, out of the view, so only the crosswalk differs.
    let scene = |generation: &str, built_up: bool| {
        let mut t = decode_tile(key(), generation, &[]).unwrap();
        road(&mut t, "primary", &[(1000, 2048), (3000, 2048)], None);
        road(&mut t, "minor", &[(2000, 2048), (2000, 1500)], None);
        if built_up {
            houses(&mut t, 1800, 2200, 1900);
            houses(&mut t, 1800, 2200, 2150);
        }
        Arc::new(t)
    };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 0.0));
    let eye = target + up * 15.0 - n * 2.0;
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: (target - eye).normalize().as_vec3(),
        up: n.as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up + e * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let show = |capture: &mut Capture, tile: Arc<VectorTile>| {
        link.want([tile]).unwrap();
        let start = Instant::now();
        loop {
            capture.frame(&inputs).unwrap();
            if link.status().gpu_tiles == 1 {
                capture.frame(&inputs).unwrap();
                return capture.frame(&inputs).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
    };
    let town = show(&mut capture, scene("town", true));
    let country = show(&mut capture, scene("country", false));
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("crosswalk.png")).unwrap();
        let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&town).unwrap();
    }
    let luma = |p: &[u8]| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
    let whiter = town
        .as_chunks::<4>()
        .0
        .iter()
        .zip(country.as_chunks::<4>().0)
        .filter(|(a, b)| luma(*a) > luma(*b) + 30.0)
        .count();
    let darker = town
        .as_chunks::<4>()
        .0
        .iter()
        .zip(country.as_chunks::<4>().0)
        .filter(|(a, b)| luma(*a) + 3.0 < luma(*b))
        .count();
    eprintln!("crosswalk: {whiter} pixels whiter, {darker} darker");
    assert!(whiter > 1000, "{whiter} pixels whiter");
    assert_eq!(darker, 0);
}

/// Wet streets mirror their lamps at night: from 1.7 m up on a lit secondary street, looking
/// along it, the rain brings out the lamps' reflections on the road, streaks brighter than any of
/// the dry street's pixels there, where the dry road only shows their pools.
#[test]
fn wet_streets_mirror_their_lamps_at_night() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let at = |x: f64, y: f64, h: f64| {
        let (lat, lon) = geo(key(), DVec2::new(x, y), 4096);
        DVec3::from(to_ecef(lat, lon, h))
    };
    let (lat, lon) = geo(key(), DVec2::new(1500.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = decode_tile(key(), "street", &[]).unwrap();
    road(&mut t, "secondary", &[(1200, 2048), (2900, 2048)], None);
    houses(&mut t, 1200, 2900, 2100);
    houses(&mut t, 1200, 2900, 1960);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    // The lamps' reflections alone: the traffic's headlights would outshine them.
    capture.add_pass_with(|gpu, layout| {
        Box::new(Buildings::new(gpu, layout, Arc::clone(&link)).test_without_traffic())
    });
    link.want([Arc::new(t)]).unwrap();
    let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let eye = at(1500.0, 2052.0, 1.7);
    let forward = (at(1700.0, 2052.0, 0.0) - eye).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 40_f32.to_radians(),
        sun: (-up * 0.5 + n).normalize().as_vec3(),
        exposure: Exposure::Manual(0.18 * 131_072.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    capture.frame(&inputs).unwrap();
    let dry = capture.frame(&inputs).unwrap();
    capture.renderer_mut().set_wetness(1.0);
    capture.frame(&inputs).unwrap();
    let wet = capture.frame(&inputs).unwrap();
    capture.renderer_mut().set_wetness(0.0);
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("street-night-dry.png", &dry), ("street-night-wet.png", &wet)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    // The road ahead: the frame's lower half, between the lines its edges run along.
    let luma = |pixels: &[u8], x: u32, y: u32| {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
    };
    let road: Vec<(u32, u32)> = (SIZE.1 / 2 + 4..SIZE.1)
        .flat_map(|y| (SIZE.0 * 3 / 8..SIZE.0 * 5 / 8).map(move |x| (x, y)))
        .collect();
    let brightest_dry = road.iter().map(|&(x, y)| luma(&dry, x, y)).fold(0.0, f64::max);
    let streaks = road.iter().filter(|&&(x, y)| luma(&wet, x, y) > brightest_dry + 10.0).count();
    eprintln!(
        "wet street: {streaks} road pixels brighter than the dry road's brightest ({brightest_dry:.0})"
    );
    assert!(streaks > 30, "{streaks} reflection pixels");
}

/// Traffic moves along the roads at night: from 30 m up at the east end of a primary road in open
/// country (no streetlamps), looking west along it, cars coming show white headlights and cars
/// going red taillights, and two seconds later they have moved; by day nothing moves.
#[test]
fn traffic_moves_along_the_roads_at_night() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let at = |x: f64, y: f64, h: f64| {
        let (lat, lon) = geo(key(), DVec2::new(x, y), 4096);
        DVec3::from(to_ecef(lat, lon, h))
    };
    let (lat, lon) = geo(key(), DVec2::new(2400.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = decode_tile(key(), "traffic", &[]).unwrap();
    road(&mut t, "primary", &[(1200, 2048), (2900, 2048)], None);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let eye = at(2950.0, 2056.0, 30.0);
    let frame = |capture: &mut Capture, sun: DVec3, exposure: Exposure, dt: f32| {
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (at(2300.0, 2048.0, 0.0) - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure,
            dt,
        };
        capture.frame(&inputs).unwrap()
    };
    let (night_sun, night) = (-up * 0.5 + n, Exposure::Manual(0.18 * 131_072.0));
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        frame(&mut capture, night_sun, night, 1.0 / 60.0);
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    // The clock moves on after each frame by its time step: a frame's `dt` shows in the next.
    let first = frame(&mut capture, night_sun, night, 2.0);
    let later = frame(&mut capture, night_sun, night, 1.0 / 60.0);
    let (day_sun, day) = (up + n * 0.3, Exposure::Manual(8.0));
    let day_first = frame(&mut capture, day_sun, day, 2.0);
    let day_later = frame(&mut capture, day_sun, day, 1.0 / 60.0);
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("traffic-night.png", &first), ("traffic-night-2s.png", &later)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    let px = |p: &[u8]| [p[0], p[1], p[2]].map(i32::from);
    let white = first.as_chunks::<4>().0.iter().filter(|p| px(*p).iter().all(|&c| c > 120)).count();
    // Tail lamps are faint, 30 cd against the headlights' 2 000.
    let red = first
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            let [r, g, _] = px(*p);
            r > 40 && r > 2 * g
        })
        .count();
    let moved = |a: &[u8], b: &[u8]| {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .filter(|(a, b)| px(*a).iter().zip(px(*b)).any(|(x, y)| (x - y).abs() > 30))
            .count()
    };
    let (night_moved, day_moved) = (moved(&first, &later), moved(&day_first, &day_later));
    eprintln!(
        "traffic: {white} white and {red} red pixels at night, {night_moved} moved in 2 s; {day_moved} by day"
    );
    assert!(white > 4 && red >= 2, "{white} white, {red} red");
    assert!(night_moved > 20, "{night_moved} pixels moved");
    assert_eq!(day_moved, 0);
}

#[test]
fn streetlamps_light_their_street_at_night_and_are_off_by_day() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    // A street of houses, and the same houses with no street: different generations, so each
    // replaces the other at once.
    let town = |generation: &str, lit: bool| {
        let mut t = decode_tile(key(), generation, &[]).unwrap();
        if lit {
            road(&mut t, "secondary", &[(1200, 2048), (2900, 2048)], None);
        }
        houses(&mut t, 1200, 2900, 2100);
        houses(&mut t, 1200, 2900, 1960);
        Arc::new(t)
    };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    // The street's lamps alone: its asphalt would change the frame by day.
    capture.add_pass_with(|gpu, layout| {
        Box::new(Buildings::new(gpu, layout, Arc::clone(&link)).test_without_roads())
    });
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 0.0));
    let frame = |capture: &mut Capture, sun: DVec3, exposure: Exposure| {
        let eye = target + n * 400.0 + up * 250.0;
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 50_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure,
            dt: 1.0 / 60.0,
        };
        capture.frame(&inputs).unwrap();
        capture.frame(&inputs).unwrap()
    };
    let night_sun = -up * 0.5 + n;
    // An eye adapted to a lit street: middle grey at about 1 cd/m², -17 EV. The auto exposure's
    // floor stops at -13 EV for now (post.rs), where a street's 0.4 cd/m² is all but black.
    let night = Exposure::Manual(0.18 * 131_072.0);
    let show = |capture: &mut Capture, tile: Arc<VectorTile>| {
        link.want([tile]).unwrap();
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            frame(capture, night_sun, night);
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        let dark = frame(capture, night_sun, night);
        let day = frame(capture, up + e, Exposure::Manual(8.0));
        (dark, day)
    };
    let (lit_night, lit_day) = show(&mut capture, town("lit", true));
    let (dark_night, dark_day) = show(&mut capture, town("dark", false));
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let dir = std::path::Path::new(&out).join("scenery-captures");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, pixels) in [("streetlamps-night.png", &lit_night), ("streetlamps-none.png", &dark_night)] {
            let file = std::fs::File::create(dir.join(name)).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(pixels).unwrap();
        }
    }
    let luma = |pixels: &[u8]| -> Vec<f64> {
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0)
            .collect()
    };
    let (lit, dark) = (luma(&lit_night), luma(&dark_night));
    // Pixels the street's lamps brighten, by at least 4 levels, and those they leave alone.
    let brighter = lit.iter().zip(&dark).filter(|(a, b)| **a > **b + 4.0).count();
    let darker = lit.iter().zip(&dark).filter(|(a, b)| **a + 4.0 < **b).count();
    let changed_by_day =
        lit_day.iter().zip(&dark_day).filter(|(a, b)| (i32::from(**a) - i32::from(**b)).abs() > 2).count();
    eprintln!(
        "streetlamps: {brighter} pixels brighter at night, {darker} darker; {changed_by_day} changed by day"
    );
    assert!(brighter > 2000, "only {brighter} pixels lit by the street's lamps");
    assert_eq!(darker, 0);
    assert_eq!(changed_by_day, 0, "lamps showing by day");
}

#[test]
fn houses_give_off_less_window_light_than_towers() {
    let s = surface(100.0);
    let small = ring(&[(1000, 1000), (1100, 1000), (1100, 1100), (1000, 1100)]);
    let share = |height: f64| {
        let m = build_buildings(&tile(small.clone(), Vec::new(), Some(height)), &s).unwrap();
        // Its parapet and plant have no windows.
        let shares: Vec<f32> = m.vertices.iter().map(BuildingVertex::windows).filter(|s| *s > 0.0).collect();
        assert!(shares.windows(2).all(|w| w[0] == w[1]), "one share per building");
        shares[0]
    };
    // A house a fifth of the full light, a block of flats or an office all of it, and between them
    // a blend, kept to a 63rd beside the facade (`facade_and_share`).
    assert!((share(5.0) - 0.2).abs() < 0.008);
    assert!((share(40.0) - 1.0).abs() < 0.008);
    let middle = share(10.5);
    assert!((middle - 0.6).abs() < 0.01, "{middle}");
    // A big low building, about 190 m square here, is a warehouse or a hall: a house's share,
    // and the full share once it is a tower.
    let big = ring(&[(1000, 1000), (1440, 1000), (1440, 1440), (1000, 1440)]);
    let box_share = |height: f64| {
        let m = build_buildings(&tile(big.clone(), Vec::new(), Some(height)), &s).unwrap();
        m.vertices[0].windows()
    };
    assert!((box_share(18.0) - 0.2).abs() < 0.008);
    assert!((box_share(60.0) - 1.0).abs() < 0.008);
    // Water's channel holds its fetch instead, for its whitecaps: a lake 0.8 of the open sea's,
    // a river none. The shader lights no windows on water.
    let fetch = |class: &str| {
        let m = build_buildings(&with_water(decode_tile(key(), "test", &[]).unwrap(), class), &s).unwrap();
        let water: Vec<f32> =
            m.vertices.iter().filter(|v| v.material() == WATER).map(BuildingVertex::windows).collect();
        assert!(!water.is_empty() && water.windows(2).all(|w| w[0] == w[1]));
        water[0]
    };
    assert!((fetch("lake") - 0.8).abs() < 0.003);
    assert_eq!(fetch("river"), 0.0);
    assert_eq!(fetch("ocean"), 1.0);
}

/// Adds a wood over the square `x0`..`x1`, `y0`..`y1` (tile units) to `tile`'s landcover.
fn wood(tile: &mut VectorTile, (x0, y0): (i32, i32), (x1, y1): (i32, i32)) {
    tile.landcover.push(VectorFeature {
        id: Some(tile.landcover.len() as u64 + 500),
        ordinal: tile.landcover.len() as u32,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(x0, y0), (x0, y1), (x1, y1), (x1, y0)]),
            holes: Vec::new(),
        }]),
        attributes: Landcover { class: Some("wood".into()), subclass: Some("forest".into()) },
    });
}

/// The trees of `tile` on `s`, and their feet in ECEF.
fn trees_of(tile: &VectorTile, s: &SurfaceSnapshot) -> (Vec<Tree>, TreeStats, Vec<DVec3>) {
    let centre = crate::mesh::tile_centre(tile.key);
    let (trees, stats) = place_trees(tile, s, centre, &[], &mut crate::mesh::Dependencies::default());
    let feet = trees.iter().map(|t| centre + DVec3::from_array(t.foot.map(f64::from))).collect();
    (trees, stats, feet)
}

/// A wood fills with trees about 14 m apart, on the ground, inside it, and clear of the road
/// through it; the same tile places the same trees again.
#[test]
fn trees_fill_a_wood_clear_of_its_road() {
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1000, 1000), (2000, 2000));
    road(&mut t, "minor", &[(500, 1500), (2500, 1500)], None);
    let (trees, stats, feet) = trees_of(&t, &s);
    // The square's side in metres, from its corners on the ground.
    let side = on_tile(key(), 1000.0, 1000.0).distance(on_tile(key(), 2000.0, 1000.0));
    let expected = side * side / (14.0 * 14.0);
    let n = trees.len() as f64;
    // The road takes a strip 2 x 7 m wide out of it.
    assert!(
        (n / expected - (1.0 - 14.0 / side)).abs() < 0.08,
        "{n} trees, about {expected:.0} expected; {stats:?}"
    );
    assert!(stats.cleared > 10 && !stats.limited && stats.missing_surface == 0, "{stats:?}");
    assert_eq!(stats.trees, trees.len());
    let road_lat = geo(key(), DVec2::new(1500.0, 1500.0), 4096).0;
    let (lat_lo, lat_hi) =
        (geo(key(), DVec2::new(1500.0, 2000.0), 4096).0, geo(key(), DVec2::new(1500.0, 1000.0), 4096).0);
    for (tree, foot) in trees.iter().zip(&feet) {
        let ll = from_ecef(foot.to_array());
        let ground = s.sample(ll.lat, ll.lon).height_ellipsoid;
        assert!((ll.altitude - ground).abs() < 0.01, "a foot {} m off the ground", ll.altitude - ground);
        assert!(
            (ll.lat - road_lat).abs() * 6.37e6 > 7.0,
            "a tree {:.1} m from the road",
            (ll.lat - road_lat).abs() * 6.37e6
        );
        assert!(ll.lat > lat_lo && ll.lat < lat_hi, "a tree outside the wood");
        assert!((10.0..=26.0).contains(&tree.height) && tree.radius > 2.0 && tree.radius < 10.0, "{tree:?}");
    }
    // Conifers first.
    assert!(trees.windows(2).all(|w| w[0].conifer() >= w[1].conifer()));
    assert_eq!(trees, trees_of(&t, &s).0);
}

/// By the sea about a third of the trees are conifers; in the mountains, all.
#[test]
fn conifers_take_over_with_height() {
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1000, 1000), (2000, 2000));
    let (_, low, _) = trees_of(&t, &surface(10.0));
    let (high_trees, high, _) = trees_of(&t, &surface(2000.0));
    let share = low.conifers as f64 / low.trees as f64;
    assert!((share - 0.3).abs() < 0.05, "{share:.2} conifers at sea level");
    assert_eq!(high.conifers, high.trees);
    assert!(high_trees.iter().all(|t| t.conifer() && t.height >= 14.0));
}

/// An airport kit's structure standing in a wood keeps its trees out: none stand inside its mask,
/// the rest of the wood is as full, and a mask elsewhere changes nothing.
#[test]
fn no_tree_stands_inside_an_exclusion_mask() {
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1000, 1000), (2000, 2000));
    let centre = crate::mesh::tile_centre(t.key);
    let place = |masks: &[ExclusionPolygon]| {
        let (trees, stats) = place_trees(&t, &s, centre, masks, &mut crate::mesh::Dependencies::default());
        (trees.iter().map(|t| centre + DVec3::from_array(t.foot.map(f64::from))).collect::<Vec<_>>(), stats)
    };
    let mask = |(x0, y0): (f64, f64), (x1, y1): (f64, f64)| {
        let p = |x: f64, y: f64| geo(key(), DVec2::new(x, y), 4096);
        ExclusionPolygon::new(vec![p(x0, y0), p(x0, y1), p(x1, y1), p(x1, y0)]).unwrap()
    };
    let (all, _) = place(&[]);
    let hangar = mask((1200.0, 1200.0), (1500.0, 1400.0));
    let (kept, stats) = place(std::slice::from_ref(&hangar));
    let inside = |p: &DVec3| {
        let ll = from_ecef(p.to_array());
        hangar.contains(ll.lat, ll.lon)
    };
    let under = all.iter().filter(|p| inside(p)).count();
    assert!(under > 50, "{under} trees under the hangar's mask without it");
    assert!(!kept.iter().any(inside), "a tree inside the mask");
    assert_eq!(kept.len() + under, all.len(), "{stats:?}");
    assert_eq!(place(&[mask((3000.0, 3000.0), (3100.0, 3100.0))]).0, all);
}

/// In the mountains, where a wood is all conifers, along a river's bank it is about half
/// broadleaves, cottonwoods and aspens, out to 100 m from the water.
#[test]
fn broadleaves_line_the_water_in_a_mountain_wood() {
    let s = surface(2000.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1000, 1000), (2000, 2000));
    t.water.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(2000, 1000), (2000, 2000), (2600, 2000), (2600, 1000)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("river".into()), intermittent: None, brunnel: None },
    });
    let (trees, stats, feet) = trees_of(&t, &s);
    let bank = geo(key(), DVec2::new(2000.0, 1500.0), 4096);
    let (mut near, mut far) = ((0, 0), (0, 0));
    for (tree, foot) in trees.iter().zip(&feet) {
        let ll = from_ecef(foot.to_array());
        let off = (bank.1 - ll.lon) * ll.lat.cos() * 6.37e6;
        let count = if off < 95.0 {
            &mut near
        } else if off > 105.0 {
            &mut far
        } else {
            continue;
        };
        count.0 += 1;
        count.1 += usize::from(tree.conifer());
    }
    let share = near.1 as f64 / near.0 as f64;
    assert!(near.0 > 150 && (share - 0.55).abs() < 0.1, "{near:?} within 100 m of the bank");
    assert_eq!(far.0, far.1, "{far:?} further off");
    // The count takes in the trees from 95 to 100 m off too.
    assert!((near.0..near.0 + near.0 / 8).contains(&stats.riparian), "{stats:?}, {near:?}");
}

/// Woods hold nine species: in the mountains spruce and fir lead the conifers and pines are
/// fewer; by the sea white pine, the other pines and hemlock lead, and maples and oaks the
/// broadleaves, with birches; by a mountain river the broadleaves are mostly cottonwoods, the rest
/// aspens. Each conifer is a conifer species and each broadleaf a broadleaf one, its crown as wide
/// as its species is.
#[test]
fn woods_hold_species_by_height_and_by_water() {
    let mix = |t: &VectorTile, s: &SurfaceSnapshot| {
        let (trees, _, _) = trees_of(t, s);
        let mut counts = [0usize; SPECIES.len()];
        for tree in &trees {
            assert_eq!(tree.conifer(), tree.species < CONIFERS, "{tree:?}");
            let spread =
                f64::from(tree.radius) / f64::from(tree.height) / SPECIES[tree.species as usize].spread;
            assert!((0.84..1.16).contains(&spread), "{tree:?}");
            counts[tree.species as usize] += 1;
        }
        counts.map(|n| n as f64 / trees.len() as f64)
    };
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1000, 1000), (2000, 2000));
    let high = mix(&t, &surface(2500.0));
    let low = mix(&t, &surface(10.0));
    eprintln!("species at 2 500 m {high:.2?}, by the sea {low:.2?}");
    // At 2 500 m all conifers, about 0.66 spruce and fir and 0.28 pines, no white pine.
    assert!(high[0] > 0.55 && high[1] < 0.35 && high[2] == 0.0, "{high:?}");
    assert!(high[CONIFERS as usize..].iter().sum::<f64>() == 0.0, "{high:?}");
    // By the sea 0.3 conifers, most of them pines and hemlock; the broadleaves maples and oaks
    // more than birches, no aspens or cottonwoods.
    assert!(low[1] + low[2] + low[3] > 2.0 * low[0] && low[2] > low[1], "{low:?}");
    assert!(low[7] + low[8] > low[5] && low[5] > 0.0 && low[4] + low[6] == 0.0, "{low:?}");
    // By a river at 2 000 m: the broadleaves near the bank mostly cottonwood.
    t.water.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(2000, 1000), (2000, 2000), (2600, 2000), (2600, 1000)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("river".into()), intermittent: None, brunnel: None },
    });
    let river = mix(&t, &surface(2000.0));
    assert!(river[6] > river[4] && river[4] > 0.0 && river[5] + river[7] + river[8] == 0.0, "{river:?}");
    // A pick at the very end of the weights falls on a species with weight, never on one with
    // none (at the tree line Douglas fir's weight is 0, and it ends the conifers' list).
    assert_eq!(crate::trees::species(true, 3000.0, false, 1.0), 1);
    // The shader reads the same greens.
    let constants = crate::trees::tree_constants();
    assert!(constants.contains("const TREE_SPECIES: u32 = 9u;"), "{constants}");
    assert!(constants.contains(&format!("vec3f({:?}, ", SPECIES[3].green[0])), "{constants}");
}

/// A wood across two tiles is one grid of trees: each tree is placed by one tile, none twice,
/// and the strip along the seam is as full as the rest.
#[test]
fn trees_agree_across_a_tile_seam() {
    let s = surface(100.0);
    let west_key = key();
    let east_key = TileKey { x: key().x + 1, ..key() };
    let mut west = decode_tile(west_key, "test", &[]).unwrap();
    let mut east = decode_tile(east_key, "test", &[]).unwrap();
    // One wood 500 units each side of the seam, in each tile's units, buffered past the seam as
    // the tiles' polygons are.
    wood(&mut west, (3596, 1000), (4196, 1600));
    wood(&mut east, (-100, 1000), (500, 1600));
    let (_, _, a) = trees_of(&west, &s);
    let (_, _, b) = trees_of(&east, &s);
    assert!(!a.is_empty() && !b.is_empty());
    let all: Vec<DVec3> = a.iter().chain(&b).copied().collect();
    let closest = all
        .iter()
        .enumerate()
        .flat_map(|(i, p)| all[i + 1..].iter().map(move |q| p.distance(*q)))
        .fold(f64::INFINITY, f64::min);
    assert!(closest > 14.0 * 0.3, "two trees {closest:.1} m apart");
    let side = on_tile(west_key, 3596.0, 1000.0).distance(on_tile(west_key, 4096.0, 1000.0));
    let tall = on_tile(west_key, 3596.0, 1000.0).distance(on_tile(west_key, 3596.0, 1600.0));
    let expected = 2.0 * side * tall / (14.0 * 14.0);
    assert!(
        (all.len() as f64 / expected - 1.0).abs() < 0.1,
        "{} trees, about {expected:.0} expected",
        all.len()
    );
}

/// The shapes: each a run of whole triangles within a unit tree, reaching its top, their normals
/// unit length; the far ones a fraction of the near ones' triangles; corners shared.
#[test]
fn tree_shapes_are_unit_trees() {
    let shapes = tree_shapes();
    let ranges = [&shapes.conifer, &shapes.broadleaf, &shapes.far_conifer, &shapes.far_broadleaf];
    assert_eq!(ranges.iter().map(|r| r.len()).sum::<usize>(), shapes.indices.len());
    for range in ranges {
        assert!(!range.is_empty() && range.len() % 3 == 0, "{range:?}");
        let shape: Vec<&TreeVertex> = shapes.indices[range.start as usize..range.end as usize]
            .iter()
            .map(|&i| &shapes.vertices[i as usize])
            .collect();
        for vertex in &shape {
            let [x, y, z] = vertex.position;
            assert!(x.hypot(y) <= 1.0 + 1e-5 && (0.0..=1.0 + 1e-5).contains(&z), "{vertex:?}");
            let n = vertex.normal;
            assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-4);
        }
        let top = shape.iter().map(|v| v.position[2]).fold(0.0, f32::max);
        assert!((top - 1.0).abs() < 1e-5, "{range:?} reaches {top}");
    }
    let triangles = |r: &std::ops::Range<u32>| r.len() / 3;
    assert_eq!((triangles(&shapes.conifer), triangles(&shapes.broadleaf)), (38, 58));
    assert_eq!((triangles(&shapes.far_conifer), triangles(&shapes.far_broadleaf)), (6, 8));
    // Far fewer vertices than corners.
    assert!(
        shapes.vertices.len() * 2 < shapes.indices.len(),
        "{} vertices for {} corners",
        shapes.vertices.len(),
        shapes.indices.len()
    );
}

/// Every triangle in every tree shape has nonzero area and outward winding; both near and far
/// broadleaf crowns are closed 2-manifolds with capped top and bottom poles.
#[test]
fn broadleaf_crowns_are_closed_and_every_tree_triangle_has_nonzero_area() {
    let shapes = tree_shapes();
    let all = [
        ("conifer", &shapes.conifer),
        ("broadleaf", &shapes.broadleaf),
        ("far_conifer", &shapes.far_conifer),
        ("far_broadleaf", &shapes.far_broadleaf),
    ];
    for (name, range) in all {
        let idx = &shapes.indices[range.start as usize..range.end as usize];
        for (tri_i, &tri) in idx.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] =
                tri.map(|i| DVec3::from_array(shapes.vertices[i as usize].position.map(f64::from)));
            let cross = (b - a).cross(c - a);
            let area = 0.5 * cross.length();
            assert!(area > 1e-4, "{name} triangle {tri_i} is degenerate (area {area}): {tri:?}");
            // Outward winding agrees with each corner's outward normal.
            for i in tri {
                let vn = DVec3::from_array(shapes.vertices[i as usize].normal.map(f64::from));
                assert!(
                    cross.dot(vn) > 0.0,
                    "{name} triangle {tri_i} faces inward against vertex normal {vn:?}"
                );
            }
        }
    }

    // Both broadleaf crowns (excluding the near trunk) must be closed, consistently wound
    // 2-manifolds whose north (z == 1.0) and south (z == 0.24) poles are capped by `sides` faces.
    for (name, range, sides) in
        [("broadleaf", &shapes.broadleaf, 8usize), ("far_broadleaf", &shapes.far_broadleaf, 4usize)]
    {
        let idx = &shapes.indices[range.start as usize..range.end as usize];
        let mut directed = std::collections::BTreeMap::<(u16, u16), usize>::new();
        let mut top_pole_tris = 0usize;
        let mut bottom_pole_tris = 0usize;
        for &tri in idx.as_chunks::<3>().0 {
            if tri.iter().all(|&i| shapes.vertices[i as usize].crown < 0.5) {
                continue;
            }
            let [i0, i1, i2] = tri;
            for (u, v) in [(i0, i1), (i1, i2), (i2, i0)] {
                *directed.entry((u, v)).or_default() += 1;
            }
            if tri.iter().any(|&i| (shapes.vertices[i as usize].position[2] - 1.0).abs() < 1e-5) {
                top_pole_tris += 1;
            }
            if tri.iter().any(|&i| (shapes.vertices[i as usize].position[2] - 0.24).abs() < 1e-5) {
                bottom_pole_tris += 1;
            }
        }
        assert_eq!(top_pole_tris, sides, "{name} top cap triangles");
        assert_eq!(bottom_pole_tris, sides, "{name} bottom cap triangles");
        for (&(u, v), &count) in &directed {
            assert_eq!(count, 1, "{name} directed edge ({u}, {v}) appears {count} times");
            assert_eq!(
                directed.get(&(v, u)).copied(),
                Some(1),
                "{name} open or flipped boundary edge ({u}, {v})"
            );
        }
    }
}

/// The frame looking north across a tile from 400 m south of the middle of its wood (if any),
/// 40 m up, by day, once the tile is resident.
fn wood_frame(with_wood: bool) -> Option<Vec<u8>> {
    wood_frame_on(with_wood, SUMMER_DAY_OF_YEAR, 0.0)
}

/// [`wood_frame`] on `day` of the year, under `snow` cover from the weather.
fn wood_frame_on(with_wood: bool, day: f32, snow: f32) -> Option<Vec<u8>> {
    use vfs_render::{Capture, Exposure, FrameInputs};
    let mut capture = Capture::for_test(160, 120)?;
    if snow > 0.0 {
        capture.renderer_mut().set_snow_cover(snow);
    }
    let s = surface(100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    if with_wood {
        wood(&mut t, (1500, 1500), (2600, 2600));
    }
    // A building keeps the tile resident either way.
    t.buildings.push(VectorFeature {
        id: Some(9),
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(100, 100), (100, 140), (140, 140), (140, 100)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(6.0), ..Building::default() },
    });
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    link.set_day_of_year(day);
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let (lat, lon) = geo(key(), DVec2::new(2048.0, 2048.0), 4096);
    let [north, _, down] = ned_basis(lat, lon).map(DVec3::from);
    let up = -down;
    let middle = DVec3::from(to_ecef(lat, lon, 100.0 - 30.0));
    let eye = middle - north * 400.0 + up * 40.0;
    let forward = (north - up * 0.05).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: (up - forward * forward.dot(up)).normalize().as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up * 0.7 + north * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    loop {
        capture.frame(&inputs).unwrap();
        if link.status().gpu_tiles == 1 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        std::thread::sleep(Duration::from_millis(10));
    }
    capture.frame(&inputs).unwrap();
    let pixels = capture.frame(&inputs).unwrap();
    if let Ok(dir) = std::env::var("VFS_SCENERY_SHOTS") {
        let name = if with_wood { "wood.png" } else { "no-wood.png" };
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).unwrap();
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 160, 120);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).unwrap();
    }
    link.shutdown();
    Some(pixels)
}

/// Not a check: draws a street of houses from 120 m off and 60 m up, the sun behind, into
/// `$VFS_SCENERY_SHOTS/houses.png`, for a look review of the roofs, siding, windows, the street
/// and its crosswalks. Run it with `--ignored` and `VFS_SCENERY_SHOTS` set.
#[test]
#[ignore = "writes a frame for look review"]
fn draw_a_street_of_houses() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (640, 360);
    let Ok(dir) = std::env::var("VFS_SCENERY_SHOTS") else { return };
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else { return };
    // The street on the reference ground, the ellipsoid, so the houses stand on their shadows:
    // sea level as deep below it as the geoid.
    let (lat, lon) = geo(key(), DVec2::new(2140.0, 2050.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    // Two rows of ten houses either side of an east-west street, 10 to 12 m wide and 13 to 16 m
    // deep, on 30 m lots, gable ends to the street or to the side; every third an L, a corner of
    // half its width and half its depth cut out, or a wing half its width 4 m off its end.
    for row in 0..4 {
        for i in 0..10 {
            let id = (row * 10 + i) as u64;
            let (w, d) = (23 + (id % 3) as i32 * 2, 30 + (id % 4) as i32 * 2);
            let (w, d) = if id.is_multiple_of(3) { (d, w) } else { (w, d) };
            let x = 1800 + i * 68;
            let y = 1900 + row * 70 + if row >= 2 { 40 } else { 0 };
            let (m, n, wing) = (w / 2, d / 2, 10);
            let exterior = match id % 6 {
                1 => ring(&[
                    (x, y),
                    (x + w, y),
                    (x + w, y + n),
                    (x + w - m, y + n),
                    (x + w - m, y + d),
                    (x, y + d),
                ]),
                4 => ring(&[
                    (x, y),
                    (x + w, y),
                    (x + w, y + d + wing),
                    (x + w - m, y + d + wing),
                    (x + w - m, y + d),
                    (x, y + d),
                ]),
                _ => ring(&[(x, y), (x + w, y), (x + w, y + d), (x, y + d)]),
            };
            t.buildings.push(VectorFeature {
                id: Some(1000 + id),
                ordinal: id as u32,
                extent: 4096,
                geometry: Geometry::Polygons(vec![Polygon { exterior, holes: Vec::new() }]),
                attributes: Building { render_height: Some(6.5 + (id % 3) as f64), ..Building::default() },
            });
        }
    }
    // A secondary road between the middle rows, a side street off it each way.
    road(&mut t, "secondary", &[(1750, 2040), (2550, 2040)], None);
    road(&mut t, "minor", &[(2190, 2040), (2190, 1860)], None);
    road(&mut t, "minor", &[(2190, 2040), (2190, 2220)], None);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    capture.add_reference_ground();
    link.want([Arc::new(t)]).unwrap();
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from);
    let up = -down;
    let middle = DVec3::from(to_ecef(lat, lon, 0.0));
    let eye = middle - north * 120.0 + up * 60.0;
    let forward = (middle - eye).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: (up - forward * forward.dot(up)).normalize().as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up * 0.6 - north * 0.6 - east * 0.5).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut pixels = Vec::new();
    for _ in 0..8 {
        pixels = capture.frame(&inputs).unwrap();
    }
    let file = std::fs::File::create(std::path::Path::new(&dir).join("houses.png")).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).unwrap();
    link.shutdown();
}

/// Not a check: draws a wood at 1 500 m beside a river from 150 m off and 60 m up, the sun
/// behind, into `$VFS_SCENERY_SHOTS/wood.png`, for a look review of the species. Run it with
/// `--ignored` and `VFS_SCENERY_SHOTS` set.
#[test]
#[ignore = "writes a frame for look review"]
fn draw_a_riverside_wood() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (640, 360);
    let Ok(dir) = std::env::var("VFS_SCENERY_SHOTS") else { return };
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else { return };
    let s = surface(1500.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    wood(&mut t, (1500, 1700), (2600, 2600));
    t.water.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(1500, 2600), (2600, 2600), (2600, 2700), (1500, 2700)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("river".into()), intermittent: None, brunnel: None },
    });
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let (lat, lon) = geo(key(), DVec2::new(2050.0, 2300.0), 4096);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from);
    let up = -down;
    let middle = DVec3::from(to_ecef(lat, lon, 1500.0));
    let eye = middle + north * 150.0 + up * 60.0;
    let forward = (middle - eye).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: (up - forward * forward.dot(up)).normalize().as_vec3(),
        fov_y: 55_f32.to_radians(),
        sun: (up * 0.7 + north * 0.5 + east * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(9.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut pixels = Vec::new();
    for _ in 0..8 {
        pixels = capture.frame(&inputs).unwrap();
    }
    let file = std::fs::File::create(std::path::Path::new(&dir).join("wood.png")).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).unwrap();
    link.shutdown();
}

/// Bare broadleaf crowns hold less snow than crowns in leaf (the user's choice): the wood by the
/// sea, about a third conifers, whitens under full cover by less in mid-January, its broadleaves
/// bare, than in July, all in leaf, though still by some. With bare crowns holding as much as
/// leafy ones it gained 67.8 levels in January against 65.6 in July; with TREE_SNOW_BARE, 50.9,
/// the conifers, keeping theirs, filling more of January's frame than the thinned bare crowns.
#[test]
fn bare_crowns_hold_less_snow_than_crowns_in_leaf() {
    const JANUARY: f32 = 14.0;
    // The mean luma the wood's pixels gain under full cover on `day`, of the pixels where the
    // wood shows against the frame without it.
    let gain = |day: f32| -> Option<f64> {
        let treeless = wood_frame_on(false, day, 0.0)?;
        let dry = wood_frame_on(true, day, 0.0).unwrap();
        let snowed = wood_frame_on(true, day, 1.0).unwrap();
        let luma = |p: &[u8]| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
        let (mut sum, mut count) = (0.0, 0.0);
        for ((a, b), c) in treeless.chunks(4).zip(dry.chunks(4)).zip(snowed.chunks(4)) {
            if a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 12) {
                sum += luma(c) - luma(b);
                count += 1.0;
            }
        }
        assert!(count > 500.0, "only {count} pixels show the wood on day {day}");
        Some(sum / count)
    };
    let Some(july) = gain(SUMMER_DAY_OF_YEAR) else { return };
    let january = gain(JANUARY).unwrap();
    eprintln!("crowns under full snow gain {july:.1} levels in July, {january:.1} in January");
    assert!(july > 10.0, "crowns in leaf under snow: {july:.1}");
    assert!(january > 0.0 && january < 0.9 * july, "bare crowns under snow: {january:.1} against {july:.1}");
}

/// A wood's trees stand on screen: against the sky and the ground beyond, a band of dark green
/// where the frame without them shows sky.
#[test]
fn a_woods_trees_stand_on_screen() {
    let Some(bare) = wood_frame(false) else { return };
    let wooded = wood_frame(true).unwrap();
    let (mut changed, mut green) = (0, 0);
    for (a, b) in bare.chunks(4).zip(wooded.chunks(4)) {
        if a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 12) {
            changed += 1;
            if b[1] >= b[0] && b[1] >= b[2] {
                green += 1;
            }
        }
    }
    eprintln!("trees: {changed} pixels changed, {green} of them green");
    assert!(changed > 500, "only {changed} pixels show trees");
    assert!(green * 10 > changed * 8, "the trees aren't green: {green} of {changed}");
}

/// Tree seasonal phenology across dates, latitudes, elevations, hemispheres and species.
#[test]
fn tree_seasons_follow_species_dates_latitudes_and_heights() {
    let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let chroma = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);

    // Conifers never change colour or crown density on any date, latitude or height.
    for sp in 0..CONIFERS {
        for &(day, lat, elev) in &[
            (15.0, 42.0, 0.0),
            (195.0, 42.0, 0.0),
            (267.0, 43.6, 1966.0),
            (329.0, 42.4, 10.0),
            (195.0, -42.0, 500.0),
        ] {
            let (col, dens) = seasonal_foliage(sp, day, lat, elev, 0.5, 0.5);
            assert_eq!(col, SPECIES[sp as usize].green, "conifer {sp} changed at day {day}");
            assert_eq!(dens, 1.0, "conifer {sp} thinned at day {day}");
        }
    }

    // KBOS (42.36°N, 6 m): July is full summer green; mid-October maples are red/orange while
    // oaks turn later and hold russet past when maples are bare; late November all are bare.
    let (maple_jul, dens_jul) = seasonal_foliage(7, SUMMER_DAY_OF_YEAR, 42.36, 6.0, 0.5, 0.5);
    assert_eq!(maple_jul, SPECIES[7].green);
    assert_eq!(dens_jul, 1.0);

    let (maple_oct, dens_oct) = seasonal_foliage(7, 286.0, 42.36, 6.0, 0.5, 0.5);
    assert!(maple_oct[0] > maple_oct[1] * 2.0, "October maple should be red/orange: {maple_oct:?}");
    assert_eq!(dens_oct, 1.0, "peak-autumn crown should remain solid before leaf drop: {dens_oct}");

    let (oak_nov1, oak_dens_nov1) = seasonal_foliage(8, 304.0, 42.36, 6.0, 0.5, 0.5);
    let (maple_nov1, maple_dens_nov1) = seasonal_foliage(7, 304.0, 42.36, 6.0, 0.5, 0.5);
    assert!(
        oak_nov1[0] > oak_nov1[1] * 1.4 && oak_dens_nov1 > maple_dens_nov1 + 0.2,
        "oak should still hold russet leaves when maple is nearly bare: oak {oak_nov1:?} ({oak_dens_nov1:.2}) vs maple {maple_nov1:?} ({maple_dens_nov1:.2})"
    );

    for sp in CONIFERS..SPECIES.len() as u32 {
        let (bare_col, bare_dens) = seasonal_foliage(sp, 329.0, 42.36, 6.0, 0.5, 0.5);
        let (sum_col, _) = seasonal_foliage(sp, SUMMER_DAY_OF_YEAR, 42.36, 6.0, 0.5, 0.5);
        assert!(
            luma(bare_col) < luma(sum_col) * 0.75,
            "species {sp} should be darker in late Nov: {bare_col:?} vs {sum_col:?}"
        );
        assert!(
            chroma(bare_col) < chroma(sum_col) * 0.4,
            "species {sp} should be greyer in late Nov: {bare_col:?} vs {sum_col:?}"
        );
        assert!((bare_dens - BARE_DENSITY).abs() < 1e-4, "species {sp} bare density {bare_dens}");
    }

    // Hopkins' elevation shift: KJAC valley aspens (43.61°N, 1 966 m) peak gold in late September
    // (Sep 25 = day 267) while sea-level aspens at 42°N are still green; higher slopes (2 600 m)
    // are further along toward bare on the same date.
    let (kjac_aspen, kjac_dens) = seasonal_foliage(4, 267.0, 43.61, 1966.0, 0.5, 0.5);
    let (sea_aspen, sea_dens) = seasonal_foliage(4, 267.0, 42.0, 0.0, 0.5, 0.5);
    let (_, slope_dens) = seasonal_foliage(4, 267.0, 43.61, 2600.0, 0.5, 0.5);
    assert!(
        kjac_aspen[0] > kjac_aspen[1] && kjac_aspen[1] > kjac_aspen[2] * 4.0,
        "KJAC valley aspen on Sep 25 should be gold: {kjac_aspen:?}"
    );
    assert_eq!(sea_aspen, SPECIES[4].green, "sea-level 42°N aspen should still be green on Sep 25");
    assert_eq!(sea_dens, 1.0);
    assert!(
        slope_dens < kjac_dens,
        "2 600 m slope aspen ({slope_dens:.2}) should be thinning earlier than 1 966 m valley ({kjac_dens:.2})"
    );

    // Hopkins' latitude shift: 48°N turns earlier in autumn and leafs out later in spring than 40°N.
    let (north_oct, _) = seasonal_foliage(7, 265.0, 48.0, 0.0, 0.5, 0.5);
    let (south_oct, _) = seasonal_foliage(7, 265.0, 40.0, 0.0, 0.5, 0.5);
    assert!(north_oct[0] > north_oct[1], "48°N maple already autumn on day 265: {north_oct:?}");
    assert_eq!(south_oct, SPECIES[7].green, "40°N maple still green on day 265");

    let (_, north_spring_dens) = seasonal_foliage(7, 118.0, 48.0, 0.0, 0.5, 0.5);
    let (_, south_spring_dens) = seasonal_foliage(7, 118.0, 40.0, 0.0, 0.5, 0.5);
    assert!(
        north_spring_dens < south_spring_dens - 0.3,
        "48°N should leaf out later than 40°N: {north_spring_dens:.2} vs {south_spring_dens:.2}"
    );

    // Southern hemisphere mirrors by 6 months: July 15 at -42°S is bare winter, Jan 15 is green.
    let (sh_jul, sh_jul_dens) = seasonal_foliage(7, 195.0, -42.0, 0.0, 0.5, 0.5);
    let (sh_jan, sh_jan_dens) = seasonal_foliage(7, 15.0, -42.0, 0.0, 0.5, 0.5);
    assert!((sh_jul_dens - BARE_DENSITY).abs() < 1e-4, "SH July should be bare: {sh_jul:?} ({sh_jul_dens})");
    assert_eq!(sh_jan, SPECIES[7].green, "SH January should be summer green");
    assert_eq!(sh_jan_dens, 1.0);

    // Tropics fade out smoothly between 32° and 20°: equatorial broadleaves stay green all year.
    let (eq_jan, eq_dens) = seasonal_foliage(7, 15.0, 15.0, 0.0, 0.5, 0.5);
    assert_eq!(eq_jan, SPECIES[7].green);
    assert_eq!(eq_dens, 1.0);
    let (_, subtrop_dens) = seasonal_foliage(7, 15.0, 26.0, 0.0, 0.5, 0.5);
    assert!(subtrop_dens > BARE_DENSITY + 0.1 && subtrop_dens < 0.9, "26°N partial swing: {subtrop_dens}");

    // Year-wrap continuity across Dec 31 -> Jan 1, including warm latitudes where oak drops late.
    let (dec31, d31) = seasonal_foliage(8, 364.9, 33.0, 0.0, 0.9, 0.5);
    let (jan1, d1) = seasonal_foliage(8, 0.1, 33.0, 0.0, 0.9, 0.5);
    for c in 0..3 {
        assert!((dec31[c] - jan1[c]).abs() < 0.01, "year-wrap colour jump: {dec31:?} vs {jan1:?}");
    }
    assert!((d31 - d1).abs() < 0.01, "year-wrap density jump: {d31} vs {d1}");

    // Conservative shadow-pass fast path: depth-only whenever no broadleaf in the elevation band
    // can thin, and discarding only when some species/jitter/height has density < 1.
    assert!(!broadleaves_can_thin(SUMMER_DAY_OF_YEAR, 42.36, 0.0, 200.0));
    assert!(!broadleaves_can_thin(15.0, 15.0, 0.0, 2000.0));
    assert!(broadleaves_can_thin(329.0, 42.36, 0.0, 200.0));
    assert!(broadleaves_can_thin(SUMMER_DAY_OF_YEAR, 43.61, 1900.0, 3000.0));
    assert!(broadleaves_can_thin(267.0, 43.61, 1900.0, 2600.0));
}

/// GPU test: a broadleaf wood in late November is darker, greyer and thinner than in July, while a
/// conifer wood is byte-for-byte unchanged, and switching the date triggers zero tile rebuilds.
#[test]
fn broadleaf_wood_is_darker_and_greyer_in_november_while_conifers_are_unchanged() {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const JULY: f32 = SUMMER_DAY_OF_YEAR;
    const LATE_NOV: f32 = 329.0;

    let render_pair = |elevation_m: f64| -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
        let mut capture = Capture::for_test(160, 120)?;
        let s = surface(elevation_m as f32);
        let make_tile = |with_wood: bool| {
            let mut t = decode_tile(key(), "test", &[]).unwrap();
            if with_wood {
                wood(&mut t, (1500, 1500), (2600, 2600));
            }
            // A small corner building keeps the tile resident without interfering with the wood.
            t.buildings.push(VectorFeature {
                id: Some(9),
                ordinal: 0,
                extent: 4096,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: ring(&[(100, 100), (100, 140), (140, 140), (140, 100)]),
                    holes: Vec::new(),
                }]),
                attributes: Building { render_height: Some(6.0), ..Building::default() },
            });
            Arc::new(t)
        };
        let (lat, lon) = geo(key(), DVec2::new(2048.0, 2048.0), 4096);
        let [north, _, down] = ned_basis(lat, lon).map(DVec3::from);
        let up = -down;
        let middle = DVec3::from(to_ecef(lat, lon, elevation_m - 30.0));
        let eye = middle - north * 400.0 + up * 40.0;
        let forward = (north - up * 0.05).normalize();
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: forward.as_vec3(),
            up: (up - forward * forward.dot(up)).normalize().as_vec3(),
            fov_y: 50_f32.to_radians(),
            sun: (up * 0.7 + north * 0.3).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));

        // First render empty tile (sky background) to mask exact tree pixels.
        link.want([make_tile(false)]).unwrap();
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
            std::thread::sleep(Duration::from_millis(10));
        }
        let bare = capture.frame(&inputs).unwrap();

        // Now add the wood and wait for it to mesh and upload.
        link.want([make_tile(true)]).unwrap();
        let start = Instant::now();
        while link.status().trees == 0 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
            std::thread::sleep(Duration::from_millis(10));
        }
        let builds_after_upload = link.status().builds;

        link.set_day_of_year(JULY);
        capture.frame(&inputs).unwrap();
        let july = capture.frame(&inputs).unwrap();

        link.set_day_of_year(LATE_NOV);
        capture.frame(&inputs).unwrap();
        let nov = capture.frame(&inputs).unwrap();

        assert_eq!(
            link.status().builds,
            builds_after_upload,
            "changing the day of year must not rebuild scenery tiles"
        );
        link.shutdown();
        Some((bare, july, nov))
    };

    // 1. High-elevation wood (1 600 m, no water -> 100% conifers): July and late November are identical.
    let Some((_, con_jul, con_nov)) = render_pair(1600.0) else { return };
    assert_eq!(con_jul, con_nov, "a conifer wood must not change between July and late November");

    // 2. Lowland wood (100 m at 42.36°N -> mostly broadleaves): late November is darker, greyer and thinner.
    let (bare, bl_jul, bl_nov) = render_pair(100.0).unwrap();
    let is_tree = |sky: &[u8], px: &[u8]| sky[..3].iter().zip(&px[..3]).any(|(a, b)| a.abs_diff(*b) > 12);
    let mut jul_count = 0usize;
    let mut nov_count = 0usize;
    let (mut jul_luma, mut nov_luma) = (0.0f64, 0.0f64);
    let (mut jul_green_excess, mut nov_green_excess) = (0.0f64, 0.0f64);
    for ((sky, j), n) in bare.chunks(4).zip(bl_jul.chunks(4)).zip(bl_nov.chunks(4)) {
        let jt = is_tree(sky, j);
        let nt = is_tree(sky, n);
        if jt {
            jul_count += 1;
            jul_luma += 0.2126 * f64::from(j[0]) + 0.7152 * f64::from(j[1]) + 0.0722 * f64::from(j[2]);
            jul_green_excess += f64::from(j[1]) - 0.5 * (f64::from(j[0]) + f64::from(j[2]));
        }
        if nt {
            nov_count += 1;
            nov_luma += 0.2126 * f64::from(n[0]) + 0.7152 * f64::from(n[1]) + 0.0722 * f64::from(n[2]);
            nov_green_excess += f64::from(n[1]) - 0.5 * (f64::from(n[0]) + f64::from(n[2]));
        }
    }
    let jul_mean_luma = jul_luma / jul_count.max(1) as f64;
    let nov_mean_luma = nov_luma / nov_count.max(1) as f64;
    let jul_mean_green = jul_green_excess / jul_count.max(1) as f64;
    let nov_mean_green = nov_green_excess / nov_count.max(1) as f64;
    eprintln!(
        "broadleaf wood: July {jul_count} px (luma {jul_mean_luma:.1}, green excess {jul_mean_green:.1}) \
         vs Nov {nov_count} px (luma {nov_mean_luma:.1}, green excess {nov_mean_green:.1})"
    );
    assert!(jul_count > 500, "too few tree pixels in July: {jul_count}");
    assert!(nov_count > 200, "too few tree pixels in November: {nov_count}");
    assert!(
        nov_count < jul_count,
        "bare broadleaf crowns should thin in November: {nov_count} vs {jul_count}"
    );
    assert!(
        nov_mean_luma < jul_mean_luma - 3.0,
        "broadleaf wood should be darker in late November: {nov_mean_luma:.1} vs {jul_mean_luma:.1}"
    );
    assert!(
        nov_mean_green < jul_mean_green * 0.55,
        "broadleaf wood should be greyer in late November: {nov_mean_green:.1} vs {jul_mean_green:.1}"
    );
}

/// The share of the frame's lower two thirds much brighter than the calm sea, looking north and
/// down at water of `class` filling the tile from 200 m, with the sun behind the eye (so no
/// glitter), under a wind of `wind` m/s from the south.
fn foam_share(class: &str, winds: &[f64]) -> Option<Vec<f64>> {
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (240, 180);
    let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
    let s = surface(0.0);
    let mut tile = decode_tile(key(), "test", &[]).unwrap();
    tile.water.push(VectorFeature {
        id: None,
        ordinal: 1,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(0, 0), (4096, 0), (4096, 4096), (0, 4096)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
    });
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(tile)]).unwrap();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let [n, _, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let pitch = 50_f64.to_radians();
    let forward = n * pitch.cos() - up * pitch.sin();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 200.0)),
        forward: forward.as_vec3(),
        up: (up * pitch.cos() + n * pitch.sin()).as_vec3(),
        fov_y: 40_f32.to_radians(),
        sun: (up * 0.6 - n * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(12.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    loop {
        capture.frame(&inputs).unwrap();
        if link.status().gpu_tiles == 1 {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    let shot = |capture: &mut Capture, wind: f64| {
        capture.renderer_mut().set_surface_wind((n * wind).as_vec3());
        capture.frame(&inputs).unwrap();
        capture.frame(&inputs).unwrap()
    };
    let luma = |p: &[u8]| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0;
    let lower = |pixels: &[u8]| pixels[(SIZE.0 * SIZE.1 / 3 * 4) as usize..].to_vec();
    let calm = lower(&shot(&mut capture, 0.0));
    let calm_mean = calm.chunks(4).map(luma).sum::<f64>() / (calm.len() / 4) as f64;
    let shares = winds
        .iter()
        .map(|&w| {
            let full = shot(&mut capture, w);
            if let Ok(dir) = std::env::var("VFS_SCENERY_SHOTS") {
                let path = std::path::Path::new(&dir).join(format!("foam-{class}-{w}.png"));
                let mut encoder = png::Encoder::new(std::fs::File::create(path).unwrap(), SIZE.0, SIZE.1);
                encoder.set_color(png::ColorType::Rgba);
                encoder.write_header().and_then(|mut w| w.write_image_data(&full)).unwrap();
            }
            let frame = lower(&full);
            frame.chunks(4).filter(|p| luma(p) > calm_mean + 40.0).count() as f64 / (frame.len() / 4) as f64
        })
        .collect();
    link.shutdown();
    Some(shares)
}

/// Whitecaps: none on calm water or in a light wind, a few percent of the open sea under foam at
/// 15 m/s, and none on a river under the same wind.
#[test]
fn the_wind_raises_whitecaps_on_open_water() {
    let Some(sea) = foam_share("ocean", &[0.0, 2.5, 15.0]) else { return };
    let river = foam_share("river", &[15.0]).unwrap();
    eprintln!("foam: sea {sea:?} at 0, 2.5 and 15 m/s; river {river:?} at 15 m/s");
    assert!(sea[0] < 0.001 && sea[1] < 0.001, "foam with little wind: {sea:?}");
    // Monahan's 3.9% at 15 m/s. The pixels counted are those 40 levels over the calm sea: a crest's
    // soft rim as well as its middle, through most of its life, so not the cover itself.
    assert!((0.005..0.08).contains(&sea[2]), "{:.3} of the sea under foam at 15 m/s", sea[2]);
    // A sunlit river's ripples sparkle where the sun glints in them, a few pixels; foam would be
    // as much as the sea's.
    assert!(river[0] < 0.1 * sea[2], "a river's whitecaps: {river:?} against the sea's {:.3}", sea[2]);
}

/// Whitecaps keep the same mean brightness from resolved crests into the sub-pixel far field, and
/// never turn into dark specks at a grazing view under overcast:
/// - At the same 45° look angle, a 1800 m far view (`cells_per_pixel > 0.25`) blends to
///   `cover * WHITECAP_MEAN_LIFE` instead of jumping ~3-4x to `cover` relative to a 150 m resolved
///   view (`cells_per_pixel < 0.1`).
/// - Guards against dark specks at a resolved grazing view under overcast (a regression guard that
///   the old foam roughness also passes, rather than a discriminator for the partial-foam
///   roughness change).
#[test]
fn whitecaps_blend_into_distance_without_dark_specks() {
    use vfs_render::{Capture, CloudLayer, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (256, 160);
    let render = |class: &str, height_m: f64, pitch_deg: f64, overcast: bool| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(SIZE.0, SIZE.1)?;
        if overcast {
            capture.renderer_mut().set_clouds(Some(CloudLayer {
                base_m: 1200.0,
                top_m: 2000.0,
                ground_m: 0.0,
                coverage: 1.0,
                visibility_m: 50_000.0,
                wind_ecef: glam::Vec3::ZERO,
                cirrus: 0.0,
                cirrus_m: 0.0,
            }));
        }
        // Ground at SEA_LEVEL_M so ocean and river lie at the exact same 1.75 m height.
        let s = surface(1.5);
        let tile = |k: TileKey| {
            let mut t = decode_tile(k, "test", &[]).unwrap();
            t.water.push(VectorFeature {
                id: None,
                ordinal: 1,
                extent: 4096,
                geometry: Geometry::Polygons(vec![Polygon {
                    exterior: ring(&[(0, 0), (4096, 0), (4096, 4096), (0, 4096)]),
                    holes: Vec::new(),
                }]),
                attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
            });
            Arc::new(t)
        };
        let tiles: Vec<_> = (-1..=1)
            .flat_map(|dx| {
                (-3..=0).map(move |dy| TileKey {
                    x: (key().x as i32 + dx) as u32,
                    y: (key().y as i32 + dy) as u32,
                    ..key()
                })
            })
            .collect();
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
        capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
        let (lat, lon) = geo(key(), DVec2::new(2048.0, 3800.0), 4096);
        // The focus first, as the application sets it: without one the worker builds every tile
        // near and, once the first frame gives it the camera, the far ones again (mesh.rs's
        // `detail_for`), and the sea and river runs took different numbers of frames to settle,
        // so their ripples stood at different times.
        link.set_focus(DVec3::from(to_ecef(lat, lon, height_m))).unwrap();
        link.want(tiles.iter().map(|&k| tile(k))).unwrap();
        let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
        let up = -d;
        let pitch = pitch_deg.to_radians();
        let forward = n * pitch.cos() - up * pitch.sin();
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, height_m)),
            forward: forward.as_vec3(),
            up: (up * pitch.cos() + n * pitch.sin()).as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: (up * 0.6 - n * 0.6 + e * 0.5).normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        // Loading takes as many frames as the uploads, paced by the wall clock, need; with no time
        // step they don't move the water's clock, so every render's ripples and foam stand at the
        // same time after the restart, however busy the machine (a loaded parallel run had left
        // the sea and the river at different phases, which read as dark specks).
        let still = FrameInputs { dt: 0.0, ..inputs };
        let start = Instant::now();
        while link.status().gpu_tiles < tiles.len() {
            capture.frame(&still).unwrap();
            assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
        }
        capture.renderer_mut().set_surface_wind((n * 15.0).as_vec3());
        capture.renderer_mut().restart();
        capture.frame(&inputs).unwrap();
        let px = capture.frame(&inputs).unwrap();
        link.shutdown();
        Some(px)
    };
    let srgb_luma = |px: &[u8], x: u32, y: u32| -> f64 {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        0.2126 * f64::from(px[i]) + 0.7152 * f64::from(px[i + 1]) + 0.0722 * f64::from(px[i + 2])
    };
    let linear_luma = |px: &[u8], x: u32, y: u32| -> f64 {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        let to_lin = |c: u8| {
            let s = f64::from(c) / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * to_lin(px[i]) + 0.7152 * to_lin(px[i + 1]) + 0.0722 * to_lin(px[i + 2])
    };
    let mean_linear_lift = |sea: &[u8], river: &[u8], rows: std::ops::Range<u32>| {
        let n = f64::from(rows.len() as u32 * SIZE.0);
        rows.flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
            .map(|(x, y)| linear_luma(sea, x, y) - linear_luma(river, x, y))
            .sum::<f64>()
            / n
    };
    // 1. Same 45 deg pitch: 150 m (resolved crests, cells_per_pixel ~0.04) vs 1800 m (far-field
    // sub-pixel mean, cells_per_pixel ~0.50). Linear luminance lift should stay matched instead of
    // jumping ~4x to `cover` without `WHITECAP_MEAN_LIFE`.
    let Some(near_sea) = render("ocean", 150.0, 45.0, false) else { return };
    let near_river = render("river", 150.0, 45.0, false).unwrap();
    let far_sea = render("ocean", 1800.0, 45.0, false).unwrap();
    let far_river = render("river", 1800.0, 45.0, false).unwrap();
    let near_lift = mean_linear_lift(&near_sea, &near_river, 40..140);
    let far_lift = mean_linear_lift(&far_sea, &far_river, 40..140);
    eprintln!(
        "whitecap linear lift at 45 deg: near(150m) {near_lift:.5}, far(1800m) {far_lift:.5} (ratio {:.2}x)",
        far_lift / near_lift.max(1e-9)
    );
    assert!(
        near_lift > 0.002 && far_lift > 0.002,
        "expected positive lift: near {near_lift:.5}, far {far_lift:.5}"
    );
    assert!(
        far_lift < near_lift * 1.8,
        "far-field whitecaps jumped above near-field linear mean: far {far_lift:.5} vs near {near_lift:.5}"
    );

    // 2. Resolved grazing view under overcast (35 m up, 12 deg down): regression guard against
    // dark specks on whitecaps (the old foam roughness passes this check too; it does not isolate
    // the partial-foam roughness change).
    let sea_ovc = render("ocean", 35.0, 12.0, true).unwrap();
    let river_ovc = render("river", 35.0, 12.0, true).unwrap();
    let dark_specks = (90..155)
        .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .filter(|&(x, y)| srgb_luma(&river_ovc, x, y) - srgb_luma(&sea_ovc, x, y) > 2.0)
        .count();
    let max_drop = (90..155)
        .flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
        .map(|(x, y)| srgb_luma(&river_ovc, x, y) - srgb_luma(&sea_ovc, x, y))
        .fold(0.0_f64, f64::max);
    eprintln!("overcast grazing whitecaps (35m): dark_specks(>2)={dark_specks}, max_drop={max_drop:.2}");
    assert_eq!(dark_specks, 0, "found {dark_specks} dark whitecap specks (max drop {max_drop:.2} levels)");
}

/// The GPU milliseconds of the G-buffer and the sun's cascades, averaged over eight frames, for
/// a tile wholly wood (or bare) seen from `height` m over its middle looking north `pitch_deg`
/// down, 640 by 360, the sun 40 degrees up; and how many trees the tile holds.
fn wood_cost(wooded: bool, height: f64, pitch_deg: f64) -> Option<(f64, f64, usize)> {
    use vfs_render::{Capture, Exposure, FrameInputs};
    let mut capture = Capture::for_test(640, 360)?;
    if !capture.set_gpu_timing(true) {
        return None;
    }
    capture.add_reference_ground();
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    if wooded {
        wood(&mut t, (0, 0), (4096, 4096));
    }
    t.buildings.push(VectorFeature {
        id: Some(9),
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(100, 100), (100, 140), (140, 140), (140, 100)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(6.0), ..Building::default() },
    });
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from);
    let up = -down;
    let pitch = pitch_deg.to_radians();
    let forward = north * pitch.cos() - up * pitch.sin();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, height)),
        forward: forward.as_vec3(),
        up: (up - forward * forward.dot(up)).normalize().as_vec3(),
        fov_y: 50_f32.to_radians(),
        sun: (up * 0.64 + east * 0.77).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", link.status());
    }
    let trees = link.status().trees;
    let (mut gbuffer, mut shadow) = (0.0, 0.0);
    for _ in 0..8 {
        capture.frame(&inputs).unwrap();
        let times = capture.gpu_times().unwrap();
        let pass = |name: &str| times.iter().filter(|(n, _)| *n == name).map(|(_, ms)| ms).sum::<f64>();
        gbuffer += pass("gbuffer") / 8.0;
        shadow += pass("terrain shadow") / 8.0;
    }
    link.shutdown();
    Some((gbuffer, shadow, trees))
}

/// Not a check: what a wholly wooded tile's trees cost the G-buffer and the cascades on this
/// machine's GPU, from in the wood and from above. Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn measure_the_trees_gpu_cost() {
    for (label, height, pitch) in
        [("from 40 m, level", 40.0, 2.0), ("from 600 m, 30 degrees down", 600.0, 30.0)]
    {
        let Some((bare_g, bare_s, _)) = wood_cost(false, height, pitch) else { return };
        let (wood_g, wood_s, trees) = wood_cost(true, height, pitch).unwrap();
        eprintln!(
            "{label}: {trees} trees; G-buffer {bare_g:.2} -> {wood_g:.2} ms, cascades {bare_s:.2} -> {wood_s:.2} ms"
        );
    }
}

#[test]
fn tile_exclusion_prefilter_skips_far_masks_and_keeps_buffer_and_antimeridian_overlaps() {
    use crate::mesh::tile_building_bounds;

    // 1. Far-off exclusion does not overlap tile bounds and leaves buildings untouched.
    let s = surface(100.0);
    let mut t = tile(ring(&[(1000, 1000), (1000, 1400), (1400, 1400), (1400, 1000)]), Vec::new(), Some(12.0));
    let (lat_min, lat_max, lon_min, lon_max) = tile_building_bounds(&t).unwrap();
    let far_mask =
        ExclusionPolygon::new(vec![(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0)]).unwrap();
    assert!(!far_mask.may_overlap_bounds(lat_min, lat_max, lon_min, lon_max));
    let built = build_buildings_with_exclusions(&t, &s, std::slice::from_ref(&far_mask)).unwrap();
    assert_eq!((built.stats.buildings, built.stats.excluded), (1, 0));

    // 2. Building extending into the MVT buffer (x < 0) is still excluded when a mask overlaps
    //    only the buffered portion outside [0, 4096].
    t.buildings[0].geometry = Geometry::Polygons(vec![Polygon {
        exterior: ring(&[(-300, 1000), (-300, 1400), (400, 1400), (400, 1000)]),
        holes: Vec::new(),
    }]);
    let p = |x: f64, y: f64| geo(key(), DVec2::new(x, y), 4096);
    let buffer_mask =
        ExclusionPolygon::new(vec![p(-250.0, 1100.0), p(-50.0, 1100.0), p(-50.0, 1300.0), p(-250.0, 1300.0)])
            .unwrap();
    let (lat_min, lat_max, lon_min, lon_max) = tile_building_bounds(&t).unwrap();
    assert!(buffer_mask.may_overlap_bounds(lat_min, lat_max, lon_min, lon_max));
    let built = build_buildings_with_exclusions(&t, &s, &[far_mask, buffer_mask]).unwrap();
    assert_eq!((built.stats.buildings, built.stats.excluded), (0, 1));

    // 3. Antimeridian tile (x = 0) with a negative buffer coordinate falls back to full longitude
    //    span so exclusions on the +180 deg side are never prefiltered out.
    let anti_key = TileKey { z: 14, x: 0, y: 6059 };
    let mut anti = decode_tile(anti_key, "test", &[]).unwrap();
    anti.buildings.push(VectorFeature {
        id: Some(1),
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(-200, 1000), (-200, 1400), (200, 1400), (200, 1000)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(12.0), ..Building::default() },
    });
    let ap = |x: f64, y: f64| geo(anti_key, DVec2::new(x, y), 4096);
    let east_side_mask = ExclusionPolygon::new(vec![
        ap(-180.0, 1100.0),
        ap(-40.0, 1100.0),
        ap(-40.0, 1300.0),
        ap(-180.0, 1300.0),
    ])
    .unwrap();
    let (lat_min, lat_max, lon_min, lon_max) = tile_building_bounds(&anti).unwrap();
    assert!(east_side_mask.may_overlap_bounds(lat_min, lat_max, lon_min, lon_max));
    let built = build_buildings_with_exclusions(&anti, &s, &[east_side_mask]).unwrap();
    assert_eq!((built.stats.buildings, built.stats.excluded), (0, 1));
}

/// The far-sea tile over `key()`, and the near region round `key()`.
fn far_key() -> TileKey {
    TileKey { z: vfs_world::vector::FAR_SEA_ZOOM, x: key().x >> 4, y: key().y >> 4 }
}
fn near_region() -> std::collections::BTreeSet<TileKey> {
    vfs_world::vector::VectorRegion::around(key()).unwrap().keys().clone()
}
/// Tile `key` all sea of `class`, its square and the buffer round it.
fn all_water(key: TileKey, class: &str) -> VectorTile {
    let mut t = decode_tile(key, "test", &[]).unwrap();
    t.water.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(-64, -64), (4160, -64), (4160, 4160), (-64, 4160)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some(class.into()), intermittent: None, brunnel: None },
    });
    t
}
/// The height over mean sea level of a point, and the z14 tile it lies on.
fn sea_at(s: &SurfaceSnapshot, p: DVec3) -> (f64, TileKey) {
    let ll = from_ecef(p.to_array());
    (ll.altitude - s.geoid(ll.lat, ll.lon), TileKey::at(ll.lat, ll.lon, 14).unwrap())
}

/// The open sea past the near region covers its far tile but for the near tiles' cells, at the near
/// sea's level, in pieces no wider than a near tile so it sags no more than the near sea does.
#[test]
fn the_far_sea_rings_the_near_tiles_at_their_level() {
    let s = surface(-20.0);
    let near = near_region();
    let far = build_far_sea(&all_water(far_key(), "ocean"), &s, &near).unwrap();
    assert_eq!((far.stats.water, far.water_first, far.stats.invalid, far.stats.limited), (1, 0, 0, 0));
    assert!(far.vertices.iter().all(|v| v.material() == WATER));
    let heights = water_msl(&far, &s);
    assert!(heights.iter().all(|h| (h - 1.75).abs() < 0.01), "{heights:?}");
    for v in &far.vertices {
        assert!(world_position(&far, v).distance(far.bounds.0) <= far.bounds.1 + 1e-3);
        // Each vertex faces its own up, so the sea's normal turns with the Earth across the tile.
        let (ll, n) = (from_ecef(world_position(&far, v).to_array()), DVec3::from(v.normal().map(f64::from)));
        let up = DVec3::new(ll.lat.cos() * ll.lon.cos(), ll.lat.cos() * ll.lon.sin(), ll.lat.sin());
        assert!(n.normalize().dot(up) > 0.9999, "{n} against {up}");
    }

    // Each cell outside the near region is covered once, and no near cell at all.
    let cell = |cx: u32, cy: u32| {
        let corner = |dx: u32, dy: u32| {
            let (lat, lon) =
                geo(far_key(), DVec2::new(f64::from(cx + dx) * 256.0, f64::from(cy + dy) * 256.0), 4096);
            DVec3::from(to_ecef(lat, lon, 1.75 + s.geoid(lat, lon)))
        };
        let (a, b, c, d) = (corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1));
        0.5 * (c - a).cross(d - b).length()
    };
    let open: f64 = (0..16)
        .flat_map(|cy| (0..16).map(move |cx| (cx, cy)))
        .filter(|&(cx, cy)| {
            !near.contains(&TileKey { z: 14, x: far_key().x * 16 + cx, y: far_key().y * 16 + cy })
        })
        .map(|(cx, cy)| cell(cx, cy))
        .sum();
    let mut drawn = 0.0;
    for t in far.triangle_vertices() {
        let [a, b, c] = t.map(|v| world_position(&far, &v));
        drawn += 0.5 * (b - a).cross(c - a).length();
        let (middle_msl, under) = sea_at(&s, (a + b + c) / 3.0);
        assert!(!near.contains(&under), "far sea over the near tile {under:?}");
        assert_eq!(vfs_world::stream::ancestor(under, far_key().z), far_key());
        // No wider than a z14 cell's diagonal, about 2.6 km here, so the chord between its vertices
        // sags some 13 cm at most, where the far tile's own 29 km would sag 16 m.
        for (p, q) in [(a, b), (b, c), (c, a)] {
            assert!(p.distance(q) < 2_600.0, "{:.0} m edge", p.distance(q));
        }
        assert!(middle_msl > 1.75 - 0.15, "the sea sags to {middle_msl:.2} m");
    }
    assert!((drawn / open - 1.0).abs() < 1e-4, "{drawn:.0} m² of {open:.0} m² of open cells");

    // Where the near region's east edge meets the far sea, the two meet at its corners at one level.
    let edge = TileKey { z: 14, x: 4964, y: key().y };
    assert!(near.contains(&edge) && !near.contains(&TileKey { x: 4965, ..edge }));
    let near_sea = build_buildings(&all_water(edge, "ocean"), &s).unwrap();
    for (x, y) in [(4096.0, 0.0), (4096.0, 4096.0)] {
        // The corner where the sea lies there, so nearness is along the ground, not the radius.
        let (lat, lon) = geo(edge, DVec2::new(x, y), 4096);
        let corner = DVec3::from(to_ecef(lat, lon, 1.75 + s.geoid(lat, lon)));
        let closest = |m: &BuildingMesh| {
            m.vertices
                .iter()
                .filter(|v| v.material() == WATER)
                .map(|v| world_position(m, v))
                .min_by(|p, q| p.distance(corner).total_cmp(&q.distance(corner)))
                .unwrap()
        };
        let (mine, theirs) = (closest(&near_sea), closest(&far));
        let (d_near, d_far) = (mine.distance(corner), theirs.distance(corner));
        assert!(d_near < 0.05 && d_far < 0.05, "{d_near:.3} and {d_far:.3} m from the corner");
        let (h_near, h_far) = (sea_at(&s, mine).0, sea_at(&s, theirs).0);
        assert!((h_near - h_far).abs() < 0.02, "{h_near:.3} m against {h_far:.3} m");
    }
}

/// A far-sea tile draws its ocean alone: not its lakes or rivers, which stand on the ground, nor a
/// tidal ocean marked intermittent; and only a far-sea tile is one.
#[test]
fn a_far_sea_tile_draws_only_its_ocean() {
    let s = surface(-20.0);
    let near = near_region();
    for class in ["lake", "river", "pond"] {
        let m = build_far_sea(&all_water(far_key(), class), &s, &near).unwrap();
        assert!(m.vertices.is_empty() && m.stats.water == 0, "{class}");
    }
    let mut tidal = all_water(far_key(), "ocean");
    tidal.water[0].attributes.intermittent = Some(true);
    assert!(build_far_sea(&tidal, &s, &near).unwrap().vertices.is_empty());
    // Without a near region the whole tile is sea.
    let whole = build_far_sea(&all_water(far_key(), "ocean"), &s, &Default::default()).unwrap();
    let ring = build_far_sea(&all_water(far_key(), "ocean"), &s, &near).unwrap();
    assert!(whole.triangles() > ring.triangles());
    assert!(build_far_sea(&all_water(key(), "ocean"), &s, &near).is_err());
}

/// The worker builds a far-sea tile round its near region, and the near region is z14 tiles alone.
#[test]
fn the_worker_builds_the_far_sea_round_its_near_region() {
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(-20.0)))).unwrap();
    assert!(link.set_near([far_key()]).is_err());
    link.set_near(near_region()).unwrap();
    link.want([Arc::new(all_water(far_key(), "ocean")), Arc::new(all_water(key(), "ocean"))]).unwrap();
    let far = await_mesh(&link, |m| m.key == far_key());
    let s = surface(-20.0);
    for t in far.triangle_vertices() {
        let middle = t.map(|v| world_position(&far, &v)).iter().sum::<DVec3>() / 3.0;
        assert!(!near_region().contains(&sea_at(&s, middle).1));
    }
    link.shutdown();
}

/// buildings-along-the-route.md, gate 15: after `set_near` with a new set, only the far-sea tiles
/// are built again, and round the new set; after `set_exclusions`, every tile is. Counted by
/// `SceneryStatus::builds`.
#[test]
fn a_new_near_set_builds_only_the_far_sea_again() {
    let s = surface(-20.0);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s.clone()))).unwrap();
    link.set_near(near_region()).unwrap();
    // Two near tiles, apart so neither looks to the other, and the far tile round them.
    let (a, b) = (key(), TileKey { x: key().x + 2, ..key() });
    link.want([
        Arc::new(all_water(far_key(), "ocean")),
        Arc::new(decode_tile(a, "test", &[]).unwrap()),
        Arc::new(decode_tile(b, "test", &[]).unwrap()),
    ])
    .unwrap();
    let settle = |builds: u64| {
        let now = Instant::now();
        while link.status().pending > 0 || link.status().builds < builds {
            assert!(now.elapsed() < Duration::from_secs(30), "{:?}", link.status());
            let _ = link.poll();
            std::thread::yield_now();
        }
        // Nothing more comes.
        std::thread::sleep(Duration::from_millis(300));
        while link.poll().is_some() {}
        link.status().builds
    };
    assert_eq!(settle(3), 3);

    // The region moves five tiles east: the far tile is built again round the new near tiles.
    let moved: std::collections::BTreeSet<TileKey> =
        vfs_world::vector::VectorRegion::route(TileKey { x: key().x + 5, ..key() })
            .unwrap()
            .keys()
            .iter()
            .copied()
            .filter(|k| k.z == key().z)
            .collect();
    link.set_near(moved.clone()).unwrap();
    // One reading: the worker may finish the build before this thread runs again, and it counts a
    // build before it stops being pending.
    let after = link.status();
    assert!(after.pending > 0 || after.builds > 3, "settled only once the far sea is built again: {after:?}");
    let far = await_mesh(&link, |m| m.key == far_key());
    let mut uncovered = 0;
    for t in far.triangle_vertices() {
        let middle = t.map(|v| world_position(&far, &v)).iter().sum::<DVec3>() / 3.0;
        let under = sea_at(&s, middle).1;
        assert!(!moved.contains(&under), "far sea over a near tile");
        uncovered += usize::from(near_region().contains(&under));
    }
    assert!(uncovered > 0, "the old near tiles left behind are the far sea's now");
    assert_eq!(settle(4), 4, "only the far tile");
    link.set_near(moved).unwrap();
    assert_eq!(settle(4), 4, "the same set again builds nothing");

    let p = |x: f64, y: f64| geo(a, DVec2::new(x, y), 4096);
    link.set_exclusions(vec![
        ExclusionPolygon::new(vec![p(100.0, 100.0), p(200.0, 100.0), p(200.0, 200.0)]).unwrap(),
    ])
    .unwrap();
    assert_eq!(settle(7), 7, "a new mask builds every tile");
    link.shutdown();
}

/// Sea over the west of tile `key` to a zigzag shore of `n` vertices near x = 2 004, with an island
/// that touches the shore at its vertex (2 000, 2 048).
fn coast(key: TileKey, n: i32) -> VectorTile {
    let mut shore: Vec<(i32, i32)> = vec![(-64, -64)];
    shore.extend((0..n).map(|i| (if i % 2 == 0 { 2000 } else { 2008 }, -64 + 4224 * i / n)));
    shore.push((2000, 4160));
    shore.push((-64, 4160));
    let island = ring(&[(2000, 2048), (1900, 1990), (1800, 2048), (1900, 2100)]);
    let mut t = all_water(key, "ocean");
    t.water[0].geometry = Geometry::Polygons(vec![Polygon { exterior: ring(&shore), holes: vec![island] }]);
    t
}

/// A far tile's coast runs to thousands of vertices round a bay, and simplified, its islands touch
/// the shore at a vertex here and there (24 times round KBOS's two coastal far tiles): the far sea
/// takes both and draws the sea round the island, where a near tile stays strict.
#[test]
fn a_far_coast_may_be_long_and_its_islands_may_touch_it() {
    let s = surface(-20.0);
    for n in [200, 3000] {
        let m = build_far_sea(&coast(far_key(), n), &s, &Default::default()).unwrap();
        assert_eq!((m.stats.water, m.stats.limited, m.stats.invalid), (1, 0, 0), "{n} vertices");
        let mut area = 0.0;
        for t in m.triangle_vertices() {
            let [a, b, c] = t.map(|v| xy(&m, world_position(&m, &v)));
            area += 0.5 * (b - a).perp_dot(c - a).abs();
            let middle = (a + b + c) / 3.0;
            assert!(middle.x < 2008.0, "sea past the shore at {middle}");
            let island = (middle.x - 1900.0).abs() / 100.0 + (middle.y - 2045.0).abs() / 55.0;
            assert!(island > 0.9, "sea over the island at {middle}");
        }
        // The tile's west to the shore, 2 004 on average, less the island's 11 000.
        let expected = 2004.0 * 4096.0 - 11_000.0;
        assert!((area / expected - 1.0).abs() < 0.005, "{area:.0} of {expected:.0}");
    }
    // A near tile's water keeps the strict rules: the touching island is refused, the long coast
    // is over its limit.
    assert_eq!(build_buildings(&coast(key(), 200), &s).unwrap().stats.invalid, 1);
    // A building in the tile, whose own courtyards may touch it, doesn't change that.
    let mut built = coast(key(), 200);
    built.buildings = square().buildings;
    let m = build_buildings(&built, &s).unwrap();
    assert_eq!((m.stats.polygons, m.stats.invalid), (1, 1));
    assert_eq!(build_buildings(&coast(key(), 3000), &s).unwrap().stats.limited, 1);
}

/// The far sea takes room on the GPU ahead of every building tile, however far off it lies: its
/// nine tiles are a few hundred kilobytes, and Boston's buildings fill the budget.
#[test]
fn the_far_sea_stands_ahead_of_every_building_for_room() {
    let focus = crate::mesh::tile_centre(key());
    let far = far_key();
    let near_d = crate::pass::standing(key(), focus + DVec3::X * 1000.0, focus);
    let far_d = crate::pass::standing(far, crate::mesh::tile_centre(far), focus);
    assert!(far_d < near_d);
    let other = TileKey { x: key().x + 1, ..key() };
    // With the budget full, the far sea's tile displaces a building tile 1 km off, and the building
    // tile can't displace it back.
    assert_eq!(
        vfs_world::residency::make_room(100, 100, far, 10, far_d, [(other, 100, near_d)]),
        Some(vec![other])
    );
    assert_eq!(vfs_world::residency::make_room(100, 100, other, 10, near_d, [(far, 100, far_d)]), None);
}

/// While the ground is arriving, a tile on its own contact-zoom raster is built at once, and a
/// tile on ground that may yet refine waits until the application says the ground has settled.
#[test]
fn tiles_on_final_ground_are_built_while_others_wait_for_the_ground_to_settle() {
    let mut ground = surface(100.0);
    raster(&mut ground, key(), 200.0);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(ground))).unwrap();
    link.set_ground_settling(true);
    let mut coarse = square();
    coarse.key.x += 1;
    link.want([Arc::new(square()), Arc::new(coarse)]).unwrap();
    let first = await_mesh(&link, |_| true);
    assert_eq!((first.key, first.parts[0].base_msl), (key(), 200.0), "the tile on final ground");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(link.status().pending, 1, "the other waits");
    assert!(link.poll().is_none());
    link.set_ground_settling(false);
    let second = await_mesh(&link, |m| m.key.x == key().x + 1);
    assert_eq!(second.parts[0].base_msl, 100.0);
    link.shutdown();
}

fn raster(s: &mut SurfaceSnapshot, key: TileKey, height: f32) {
    s.insert_tile(Arc::new(TerrainTile::from_heights(key, vec![height; TILE_SIZE * TILE_SIZE]).unwrap()))
        .unwrap();
}

/// A tile's stamp follows the rasters its points stand on. On its own contact-zoom raster, a
/// coarser raster arriving can't change its heights, and doesn't send it to be built again (it
/// did, 43 of 107 times in a KBOS capture flight); a raster arriving where it samples still does.
#[test]
fn a_coarse_raster_arriving_under_a_fine_one_leaves_the_tile_built() {
    let mut s = surface(100.0);
    raster(&mut s, key(), 100.0);
    let m = build_buildings(&square(), &s).unwrap();
    let mut coarser = s.clone();
    for z in [3, 8, 12, 13] {
        raster(&mut coarser, vfs_world::stream::ancestor(key(), z), 40.0);
    }
    assert!(!m.stamp.outdated(&coarser));
    assert_eq!(build_buildings(&square(), &coarser).unwrap().parts[0].base_msl, m.parts[0].base_msl);
    // Its own raster replaced, or one finer than its ground's, still does.
    let mut replaced = s.clone();
    raster(&mut replaced, key(), 90.0);
    assert!(m.stamp.outdated(&replaced));
    let mut coarse_only = surface(100.0);
    let coarse = build_buildings(&square(), &coarse_only).unwrap();
    raster(&mut coarse_only, vfs_world::stream::ancestor(key(), 12), 40.0);
    assert!(coarse.stamp.outdated(&coarse_only));
}

/// A river vertex stands on the lowest ground 15 m round it, so the ground there is a dependency
/// even across its tile's edge, down to that ground's own coarse raster.
#[test]
fn a_river_depends_on_the_ground_it_looks_at_over_its_tiles_edge() {
    let mut s = surface(100.0);
    raster(&mut s, key(), 100.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    t.water.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(2, 1000), (30, 1000), (30, 3000), (2, 3000)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("river".into()), intermittent: None, brunnel: None },
    });
    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.stats.water, 1);
    // West of the tile, in another z13 raster, the ground turns out lower.
    let west = vfs_world::stream::ancestor(TileKey { x: key().x - 1, ..key() }, 13);
    assert_ne!(west, vfs_world::stream::ancestor(key(), 13));
    let mut lower = s.clone();
    raster(&mut lower, west, 60.0);
    assert!(m.stamp.outdated(&lower));
    let rebuilt = build_buildings(&t, &lower).unwrap();
    let low = |m: &BuildingMesh| water_msl(m, &lower).into_iter().fold(f64::INFINITY, f64::min);
    assert!(low(&rebuilt) < low(&m) - 10.0, "{} against {}", low(&rebuilt), low(&m));
}

/// A built tile whose ground changes while the ground is still arriving keeps its mesh until the
/// ground settles, rather than be built again for each level that lands.
#[test]
fn a_built_tile_is_built_again_once_the_ground_settles() {
    let mut ground = surface(100.0);
    raster(&mut ground, key(), 200.0);
    let world = Arc::new(WorldTerrain::new(ground.clone()));
    let link = SceneryLink::new(Arc::clone(&world)).unwrap();
    link.set_ground_settling(true);
    link.want([Arc::new(square())]).unwrap();
    assert_eq!(await_mesh(&link, |_| true).parts[0].base_msl, 200.0);
    raster(&mut ground, key(), 300.0);
    world.publish(ground);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(link.status().pending, 1, "waits for the ground");
    assert!(link.poll().is_none());
    link.set_ground_settling(false);
    assert_eq!(await_mesh(&link, |_| true).parts[0].base_msl, 300.0);
    link.shutdown();
}

/// Where rings may touch, a hole could leave its exterior through one vertex they share and come
/// back through another, unseen by the segment test: every vertex of the hole's own is placed, so
/// such a polygon is refused rather than drawn past its shore (Antigravity's review). And the test
/// for touching takes coordinates anywhere in their range.
#[test]
fn a_far_hole_crossing_out_through_shared_vertices_is_refused() {
    let s = surface(-20.0);
    let mut t = all_water(far_key(), "ocean");
    let square = ring(&[(0, 0), (4000, 0), (4000, 4000), (0, 4000)]);
    // Out through the exterior's corner (0, 0), under its south side, back in at (4000, 0).
    let crossing = ring(&[(0, 0), (2000, 2000), (4000, 0), (2000, -500)]);
    t.water[0].geometry = Geometry::Polygons(vec![Polygon { exterior: square, holes: vec![crossing] }]);
    let m = build_far_sea(&t, &s, &Default::default()).unwrap();
    assert_eq!((m.stats.invalid, m.stats.water), (1, 0));
    assert!(m.vertices.is_empty());
    let (lo, hi) = (Point { x: i32::MIN, y: i32::MIN }, Point { x: i32::MAX, y: i32::MAX });
    assert!(crate::mesh::touch_at_end(lo, hi, lo, Point { x: i32::MAX, y: i32::MIN }));
    assert!(!crate::mesh::touch_at_end(lo, hi, lo, hi));
}

/// Facades go by height: houses, sheds and big boxes have sparse windows, blocks punched windows
/// or (offices, sometimes) ribbon windows, towers mostly curtain walls. The facade rides in the
/// window share's channel and leaves the share as it was.
#[test]
fn facades_go_by_height() {
    use crate::mesh::{CURTAIN, PUNCHED, RIBBON, SPARSE, facade};
    assert_eq!(facade(5.0, 100.0, false, 1), SPARSE);
    assert_eq!(facade(9.0, 100.0, true, 1), SPARSE);
    assert_eq!(facade(18.0, 10_000.0, false, 1), SPARSE);
    assert_eq!(facade(12.0, 400.0, false, 1), PUNCHED);
    let share = |height: f64, kind: u8| {
        (0..2000).filter(|&seed| facade(height, 400.0, false, seed) == kind).count() as f64 / 2000.0
    };
    assert!((share(120.0, CURTAIN) - 0.8).abs() < 0.04, "{}", share(120.0, CURTAIN));
    assert!((share(120.0, RIBBON) - 0.2).abs() < 0.04);
    assert!((share(30.0, RIBBON) - 0.3).abs() < 0.04);
    assert_eq!((share(30.0, CURTAIN), share(12.0, RIBBON)), (0.0, 0.0));
    let s = surface(100.0);
    let mut t =
        tile(ring(&[(1000, 1000), (1100, 1000), (1100, 1100), (1000, 1100)]), Vec::new(), Some(120.0));
    let id = (0..).find(|&id| facade(120.0, 1.0, false, id) == CURTAIN).unwrap();
    t.buildings[0].id = Some(id);
    let m = build_buildings(&t, &s).unwrap();
    // Its parapet and plant aside, which have no windows.
    let windowed = m.vertices.iter().filter(|v| v.windows() > 0.0);
    assert!(windowed.clone().count() > 0);
    assert!(windowed.into_iter().all(|v| v.facade() == CURTAIN && (v.windows() - 1.0).abs() < 0.008));
}

/// By day a tower's curtain wall is mostly dark glass, where a block's punched windows leave most
/// of its wall masonry: seen from 100 m off their east faces, in one colour, the tower's wall is
/// far darker.
#[test]
fn a_curtain_wall_is_mostly_glass_by_day() {
    use crate::mesh::{CURTAIN, PUNCHED, facade};
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::splat(2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    let [_, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 8.0));
    let mut wall_luma = |height: f64, kind: u8| {
        let mut t =
            tile(ring(&[(1950, 1950), (2150, 1950), (2150, 2150), (1950, 2150)]), Vec::new(), Some(height));
        t.buildings[0].id = Some((0..).find(|&id| facade(height, 1.0, false, id) == kind).unwrap());
        t.buildings[0].attributes.colour = Some("#9a8f80".into());
        let t = Arc::new(t);
        link.want([Arc::clone(&t)]).unwrap();
        let eye = target + e * 100.0;
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: (up + e).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        loop {
            capture.frame(&inputs).unwrap();
            if link.status().gpu_tiles == 1 && start.elapsed() > Duration::from_millis(300) {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        let pixels = capture.frame(&inputs).unwrap();
        if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
            let dir = std::path::Path::new(&out).join("scenery-captures");
            std::fs::create_dir_all(&dir).unwrap();
            let file = std::fs::File::create(dir.join(format!("facade-{kind}-day.png"))).unwrap();
            let mut enc = png::Encoder::new(file, SIZE.0, SIZE.1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&pixels).unwrap();
        }
        let luma: Vec<f64> = (SIZE.1 * 2 / 5..SIZE.1 * 3 / 5)
            .flat_map(|y| (SIZE.0 * 3 / 8..SIZE.0 * 5 / 8).map(move |x| ((y * SIZE.0 + x) * 4) as usize))
            .map(|i| pixels[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0)
            .collect();
        luma.iter().sum::<f64>() / luma.len() as f64
    };
    let block = wall_luma(16.0, PUNCHED);
    let tower = wall_luma(120.0, CURTAIN);
    eprintln!("wall by day: punched block {block:.1}, curtain-walled tower {tower:.1}");
    assert!(tower < 0.6 * block, "{tower:.1} against {block:.1}");
}

/// A vertical curtain-wall glass facade viewed horizontally at eye height blends smoothly from sky
/// reflection above the horizon to ground bounce below without a hard dark/bright seam by day, and
/// shows no neon-red twilight stripe along the horizon when reflecting toward a -20 degree night
/// sun.
#[test]
fn a_vertical_glass_wall_blends_across_the_horizon_without_a_red_night_band() {
    use crate::mesh::{CURTAIN, facade};
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::new(2150.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t =
        tile(ring(&[(1850, 1750), (2150, 1750), (2150, 2350), (1850, 2350)]), Vec::new(), Some(120.0));
    t.buildings[0].id = Some((0..).find(|&id| facade(120.0, 1.0, false, id) == CURTAIN).unwrap());
    t.buildings[0].attributes.colour = Some("#9a8f80".into());
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 55.0));
    // View the east-facing curtain wall at ~60 deg off-normal so glass Fresnel reflection is bright,
    // matching real oblique city tower views (e.g. KBOS longfellow-near / navyyard).
    let eye = target + e * 110.0 - n * 190.0;
    let to_eye_horiz = (e * 110.0 - n * 190.0).normalize();
    // Mirror reflection of horizontal view ray off the +e wall points along (+e, +n).
    let reflected_horiz = (e * to_eye_horiz.dot(e) - n * to_eye_horiz.dot(n)).normalize();
    let mut render = |sun: DVec3, exposure: Exposure| {
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure,
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        capture.frame(&inputs).unwrap();
        capture.frame(&inputs).unwrap()
    };
    // Day: sun high to the west (away from the reflection azimuth, no direct sun-disk glint).
    let day = render(up * 0.65 - e * 0.76, Exposure::Manual(8.0));
    let row_luma = |pixels: &[u8], y: u32| {
        let cols = 135..185;
        let sum: f64 = cols
            .clone()
            .map(|x| {
                let i = ((y * SIZE.0 + x) * 4) as usize;
                (f64::from(pixels[i]) + f64::from(pixels[i + 1]) + f64::from(pixels[i + 2])) / 3.0
            })
            .sum();
        sum / cols.len() as f64
    };
    let rows: Vec<f64> = (0..SIZE.1).map(|y| row_luma(&day, y)).collect();
    // Smooth over 5 rows (~1 storey at 220 m) so periodic spandrels don't mask a horizon cliff.
    let smoothed = |y: usize| rows[y - 2..=y + 2].iter().sum::<f64>() / 5.0;
    let upper = (65..85).map(|y| rows[y]).sum::<f64>() / 20.0;
    let lower = (155..175).map(|y| rows[y]).sum::<f64>() / 20.0;
    let max_step = (100..140).map(|y| (smoothed(y) - smoothed(y + 1)).abs()).fold(0.0_f64, f64::max);
    let max_span = (105..135).map(|y| (smoothed(y) - smoothed(y + 5)).abs()).fold(0.0_f64, f64::max);
    eprintln!(
        "glass horizon day (oblique): upper {upper:.1}, lower {lower:.1}, max 1-row step {max_step:.2}, max 5-row span {max_span:.2}"
    );
    assert!(upper > lower + 10.0, "upper sky reflection {upper:.1} should exceed lower ground {lower:.1}");
    assert!(max_step < 5.0, "hard step across horizon row: {max_step:.2} levels/row");
    assert!(max_span < 15.0, "steep horizon jump over 5 rows: {max_span:.2} levels");

    // Night: sun at -20 deg elevation directly along the reflection azimuth.
    let elev = (-20_f64).to_radians();
    let night = render(reflected_horiz * elev.cos() + up * elev.sin(), Exposure::Manual(0.18 * 8192.0));
    let row_red_excess = |y: u32| {
        let cols = 135..185;
        let sum: f64 = cols
            .clone()
            .map(|x| {
                let i = ((y * SIZE.0 + x) * 4) as usize;
                f64::from(night[i]) - f64::from(night[i + 1])
            })
            .sum();
        sum / cols.len() as f64
    };
    let baseline_red = (90..105).chain(135..150).map(row_red_excess).sum::<f64>() / 30.0;
    let peak_horizon_red = (112..128).map(row_red_excess).fold(f64::NEG_INFINITY, f64::max);
    eprintln!(
        "glass horizon night (-20 deg oblique): baseline R-G {baseline_red:.1}, peak horizon R-G {peak_horizon_red:.1}"
    );
    assert!(
        peak_horizon_red <= baseline_red + 10.0,
        "red twilight band at night horizon: peak {peak_horizon_red:.1} vs baseline {baseline_red:.1}"
    );
}

/// A tower at night is lit floor by floor: from 300 m, where each storey spans about three
/// pixels and the panes have given way to their mean, some of its floors stand out bright and the
/// rest dim, each lit floor running across the wall, so its rows vary up the tower (0.65 of
/// their mean) where a spread of shares about one mean had left them 0.36. Over many buildings
/// the share stays LIT_SHARE: from 1.2 km, where floors fall under a pixel, the distant towers
/// test reads as it did.
#[test]
fn a_tower_at_night_is_lit_floor_by_floor() {
    // Its eastern wall at the tile's centre, seen from the east.
    let Some(px) =
        tower_at_night([(1950, 1950), (2048, 1950), (2048, 2150), (1950, 2150)], (2048, 2050), 1, 300.0)
    else {
        return;
    };
    let rows = tower_rows(&px, TOWER_FRAME.1 / 5..TOWER_FRAME.1 * 4 / 5, 2.0 / 5.0..3.0 / 5.0);
    let mean = rows.iter().sum::<f64>() / rows.len() as f64;
    let spread = (rows.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rows.len() as f64).sqrt() / mean;
    eprintln!("a tower's rows at night from 300 m: mean {mean:.1}, spread {spread:.2} of the mean");
    assert!(spread > 0.5, "floors alike: {spread:.2}");
}

/// A tower's lit floors run across its wall away from the tile's centre too. A tower 100 m tall
/// 700 to 790 m east of it, its southern wall 89 m along the tile's east, seen from 300 m south:
/// the wall's two triangles meet on its diagonal, so in its middle rows its left third lies in one
/// and its right third in the other, and their rows are alike, floor by floor. Keyed by where the
/// wall stands from, along the tile centre's up, which falls away with the Earth's curve, the two
/// triangles had taken two buildings' floors (Antigravity found it).
#[test]
fn a_towers_floors_run_across_its_wall_away_from_the_tiles_centre() {
    let Some(px) =
        tower_at_night([(3600, 2000), (3800, 2000), (3800, 2100), (3600, 2100)], (3700, 2100), 2, 300.0)
    else {
        return;
    };
    // The wall's middle rows, 30 to 70 m up.
    let rows = TOWER_FRAME.1 * 3 / 8..TOWER_FRAME.1 * 5 / 8;
    let left = tower_rows(&px, rows.clone(), 0.18..0.38);
    let right = tower_rows(&px, rows, 0.62..0.82);
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (ml, mr) = (mean(&left), mean(&right));
    let covariance = left.iter().zip(&right).map(|(l, r)| (l - ml) * (r - mr)).sum::<f64>();
    let deviation = |v: &[f64], m: f64| v.iter().map(|x| (x - m).powi(2)).sum::<f64>().sqrt();
    let correlation = covariance / (deviation(&left, ml) * deviation(&right, mr));
    eprintln!(
        "a tower 700 m out at night: its wall's left and right rows, means {ml:.1} and {mr:.1}, \
         correlated {correlation:.2}"
    );
    assert!(correlation > 0.8, "the wall's floors split: {correlation:.2}");
}

/// A tower far off at night still shows its floors: from 2.5 km, where a storey spans some 1.3
/// pixels, each row of the wall averages the storeys it spans, so the rows still vary up it (by
/// 0.37 of their mean), where past a storey a pixel the floors had given way to their mean and
/// the rows varied by the building-scale noise alone (0.03).
#[test]
fn a_tower_far_off_at_night_still_shows_its_floors() {
    let Some(px) =
        tower_at_night([(1950, 1950), (2048, 1950), (2048, 2150), (1950, 2150)], (2048, 2050), 1, 2500.0)
    else {
        return;
    };
    // The wall's rows 10 to 90 m up, about 4.2 m a row, over its middle columns.
    let rows = tower_rows(&px, TOWER_FRAME.1 / 2 - 9..TOWER_FRAME.1 / 2 + 10, 0.47..0.53);
    let mean = rows.iter().sum::<f64>() / rows.len() as f64;
    let spread = (rows.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rows.len() as f64).sqrt() / mean;
    eprintln!("a tower's rows at night from 2.5 km: mean {mean:.1}, spread {spread:.2} of the mean");
    assert!(spread > 0.2, "floors gone: {spread:.2}");
}

const TOWER_FRAME: (u32, u32) = (240, 320);
/// A curtain-wall tower 100 m tall over `footprint` at night, its wall at `wall` (tile units, on
/// the ground) seen 50 m up from `distance` m east (`side` 1) or south (2): the frame's pixels.
/// None without a GPU.
fn tower_at_night(footprint: [(i32, i32); 4], wall: (i32, i32), side: u8, distance: f64) -> Option<Vec<u8>> {
    use crate::mesh::{CURTAIN, facade};
    use vfs_render::{Capture, Exposure, FrameInputs};
    let mut capture = Capture::for_test(TOWER_FRAME.0, TOWER_FRAME.1)?;
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::new(2048.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = tile(ring(&footprint), Vec::new(), Some(100.0));
    t.buildings[0].id = Some((0..).find(|&id| facade(100.0, 1.0, false, id) == CURTAIN).unwrap());
    t.buildings[0].attributes.colour = Some("#9a8f80".into());
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let (lat, lon) = geo(key(), DVec2::new(f64::from(wall.0), f64::from(wall.1)), 4096);
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 50.0));
    let eye = target + if side == 1 { e } else { -n } * distance;
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: (target - eye).normalize().as_vec3(),
        up: up.as_vec3(),
        fov_y: 30_f32.to_radians(),
        sun: (-up * 0.5 + n).normalize().as_vec3(),
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    capture.frame(&inputs).unwrap();
    let px = capture.frame(&inputs).unwrap();
    link.shutdown();
    if let Some(out) = std::env::var_os("VFS_ASSETS_OUT") {
        let name = format!("tower-floors-{}-{}-{distance}.png", wall.0, wall.1);
        let file = std::fs::File::create(std::path::Path::new(&out).join(name)).unwrap();
        let mut enc = png::Encoder::new(file, TOWER_FRAME.0, TOWER_FRAME.1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&px).unwrap();
    }
    Some(px)
}
/// The mean brightness of each of `rows` of a tower frame over its `columns` (shares of its
/// width).
fn tower_rows(px: &[u8], rows: std::ops::Range<u32>, columns: std::ops::Range<f64>) -> Vec<f64> {
    let w = TOWER_FRAME.0;
    let (from, to) = ((columns.start * f64::from(w)) as u32, (columns.end * f64::from(w)) as u32);
    rows.map(|y| {
        (from..to)
            .map(|x| {
                let i = ((y * w + x) * 4) as usize;
                px[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0
            })
            .sum::<f64>()
            / f64::from(to - from)
    })
    .collect()
}

/// Distant curtain-wall towers at night (past individual-pane fade-out) keep building-to-building
/// luminance variation instead of flattening into identical uniform blocks, while staying centred
/// on the expected `LIT_SHARE * PANE_SHARE` average.
#[test]
fn distant_curtain_towers_vary_at_night_around_their_mean() {
    use crate::mesh::{CURTAIN, facade};
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = geo(key(), DVec2::new(1880.0, 2048.0), 4096);
    let s = surface(-surface(0.0).geoid(lat, lon) as f32);
    let mut t = decode_tile(key(), "distant-towers", &[]).unwrap();
    let curtain_id = (0..).find(|&id| facade(100.0, 1.0, false, id) == CURTAIN).unwrap();
    let centres_y: [i32; 8] = [1080, 1360, 1640, 1920, 2200, 2480, 2760, 3040];
    for (idx, &cy) in centres_y.iter().enumerate() {
        t.buildings.push(VectorFeature {
            id: Some(curtain_id),
            ordinal: idx as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(1800, cy - 45), (1880, cy - 45), (1880, cy + 45), (1800, cy + 45)]),
                holes: Vec::new(),
            }]),
            // Eight buildings, each its own: alike, they'd light alike floor by floor (their
            // floors go by a hash of what their walls carry, colour among it).
            attributes: Building {
                render_height: Some(100.0),
                render_min_height: None,
                colour: Some(format!("#9a8f{:02x}", 0x80 + idx)),
                hide_3d: None,
            },
        });
    }
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [n, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 50.0));
    let eye = target + e * 1200.0;
    let forward = (target - eye).normalize();
    let right = forward.cross(up).normalize();
    let cam_up = right.cross(forward).normalize();
    let fov_y = 40_f64.to_radians();
    let tan_half_y = (fov_y * 0.5).tan();
    let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: fov_y as f32,
        sun: (-up * 0.5 + n).normalize().as_vec3(),
        exposure: Exposure::Manual(0.18 * 8192.0),
        dt: 1.0 / 60.0,
    };
    let start = Instant::now();
    while link.status().gpu_tiles != 1 {
        capture.frame(&inputs).unwrap();
        assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
    }
    capture.frame(&inputs).unwrap();
    let pixels = capture.frame(&inputs).unwrap();

    // Project each tower's east-wall centre into screen space and sample its interior pixels.
    let mut tower_lumas = Vec::with_capacity(centres_y.len());
    for &cy in &centres_y {
        let (tlat, tlon) = geo(key(), DVec2::new(1880.0, f64::from(cy)), 4096);
        let p = DVec3::from(to_ecef(tlat, tlon, 50.0)) - eye;
        let z = p.dot(forward);
        let sx = ((p.dot(right) / (z * tan_half_y * aspect)) * 0.5 + 0.5) * f64::from(SIZE.0);
        let sy = (0.5 - (p.dot(cam_up) / (z * tan_half_y)) * 0.5) * f64::from(SIZE.1);
        let cx = sx.round() as i32;
        let cy_px = sy.round() as i32;
        let mut sum = 0.0;
        let mut count = 0usize;
        for py in (cy_px - 8)..=(cy_px + 8) {
            for px in (cx - 2)..=(cx + 2) {
                if (0..SIZE.0 as i32).contains(&px) && (0..SIZE.1 as i32).contains(&py) {
                    let i = ((py as u32 * SIZE.0 + px as u32) * 4) as usize;
                    sum += (f64::from(pixels[i]) + f64::from(pixels[i + 1]) + f64::from(pixels[i + 2])) / 3.0;
                    count += 1;
                }
            }
        }
        assert!(count > 0, "tower at cy={cy} projected outside frame ({sx:.1}, {sy:.1})");
        tower_lumas.push(sum / count as f64);
    }
    let mean = tower_lumas.iter().sum::<f64>() / tower_lumas.len() as f64;
    let lo = tower_lumas.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = tower_lumas.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let spread = (hi - lo) / mean.max(1e-6);
    // Constant LIT_SHARE * PANE_SHARE renders at 70.0 sRGB for this exposure and distance.
    const BASELINE_LUMA: f64 = 70.0;
    eprintln!(
        "distant towers night luma: {tower_lumas:.1?} (mean {mean:.1} vs {BASELINE_LUMA:.1}, spread {spread:.2})"
    );
    assert!(
        (mean - BASELINE_LUMA).abs() <= 0.15 * BASELINE_LUMA,
        "skyline mean {mean:.1} drifted from constant LIT_SHARE*PANE_SHARE baseline {BASELINE_LUMA:.1}"
    );
    assert!(spread > 0.25, "distant towers lack building-to-building variation: {tower_lumas:.1?}");
    // Every tower stays bounded around the skyline average (symmetric variation around LIT_SHARE).
    assert!(lo > mean * 0.35 && hi < mean * 1.65, "extreme outlier in {tower_lumas:.1?}");
}

/// Over negative-geoid ground (such as Boston at -28 m ellipsoidal), surfaces below ellipsoid zero
/// must stay lit by a +35 deg sun by day rather than falling into planet shadow, and must never
/// leak crimson direct sunlight across the `r == BOTTOM` contour at -20 deg night.
#[test]
fn negative_geoid_walls_stay_lit_by_day_without_a_red_night_band() {
    use crate::mesh::{RIBBON, facade};
    use vfs_render::{Capture, Exposure, FrameInputs};
    const SIZE: (u32, u32) = (320, 240);
    let Some(mut capture) = Capture::for_test(SIZE.0, SIZE.1) else {
        return;
    };
    let (lat, lon) = geo(key(), DVec2::new(2150.0, 2048.0), 4096);
    // Ground at -28 m ellipsoidal (Boston's EGM96 geoid); 60 m wall spans -28 m..+32 m ellipsoidal,
    // crossing the atmosphere's `BOTTOM` sphere near mid-height.
    let s = surface((-surface(0.0).geoid(lat, lon) - 28.0) as f32);
    let mut t = tile(ring(&[(1850, 1750), (2150, 1750), (2150, 2350), (1850, 2350)]), Vec::new(), Some(60.0));
    t.buildings[0].id = Some((0..).find(|&id| facade(60.0, 1.0, false, id) == RIBBON).unwrap());
    t.buildings[0].attributes.colour = Some("#c0b8b0".into());
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    capture.add_pass_with(|gpu, layout| Box::new(Buildings::new(gpu, layout, Arc::clone(&link))));
    link.want([Arc::new(t)]).unwrap();
    let [_, e, d] = ned_basis(lat, lon).map(DVec3::from);
    let up = -d;
    let target = DVec3::from(to_ecef(lat, lon, 2.0));
    let eye = DVec3::from(to_ecef(lat, lon, 10.0)) + e * 120.0;
    let mut render = |sun: DVec3, exposure: Exposure| {
        let inputs = FrameInputs {
            eye_ecef: eye,
            forward: (target - eye).normalize().as_vec3(),
            up: up.as_vec3(),
            fov_y: 40_f32.to_radians(),
            sun: sun.normalize().as_vec3(),
            exposure,
            dt: 1.0 / 60.0,
        };
        let start = Instant::now();
        while link.status().gpu_tiles != 1 {
            capture.frame(&inputs).unwrap();
            assert!(start.elapsed() < Duration::from_secs(30), "{:?}", link.status());
        }
        capture.frame(&inputs).unwrap();
        capture.frame(&inputs).unwrap()
    };
    let day_elev = 35_f64.to_radians();
    let day = render(e * day_elev.cos() + up * day_elev.sin(), Exposure::Manual(8.0));
    let row_luma = |y: u32| {
        let cols = 120..200;
        let sum: f64 = cols
            .clone()
            .map(|x| {
                let i = ((y * SIZE.0 + x) * 4) as usize;
                (f64::from(day[i]) + f64::from(day[i + 1]) + f64::from(day[i + 2])) / 3.0
            })
            .sum();
        sum / cols.len() as f64
    };
    // Upper rows lie above ellipsoid zero (+15 m); lower rows lie below (-12 m, inside `BOTTOM`).
    let upper = (75..95).map(row_luma).sum::<f64>() / 20.0;
    let lower = (145..165).map(row_luma).sum::<f64>() / 20.0;
    eprintln!("negative-geoid wall day: upper (+15 m) {upper:.1}, lower (-12 m) {lower:.1}");
    assert!(
        lower > 0.85 * upper && lower > 100.0,
        "negative-geoid lower wall fell into false planet shadow: lower {lower:.1} vs upper {upper:.1}"
    );

    let night_elev = (-20_f64).to_radians();
    let night = render(e * night_elev.cos() + up * night_elev.sin(), Exposure::Manual(0.18 * 8192.0));
    // Warm amber night windows keep G >= 0.75 * R (R - G <= ~40 in sRGB); a crimson direct-sun
    // leak across the `r == BOTTOM` contour produces bright red pixels with R - G > 60.
    let mut red_pixels = 0usize;
    let mut max_red_excess = 0i32;
    for y in 75..170 {
        for x in 120..200 {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            let (r, g) = (i32::from(night[i]), i32::from(night[i + 1]));
            let excess = r - g;
            max_red_excess = max_red_excess.max(excess);
            if r > 80 && excess > 60 {
                red_pixels += 1;
            }
        }
    }
    eprintln!(
        "negative-geoid wall night (-20 deg): red leak pixels {red_pixels}, max pixel R-G {max_red_excess}"
    );
    assert_eq!(red_pixels, 0, "red direct-sun leak at r == BOTTOM contour: {red_pixels} pixels");
}

/// What each cached z14 vector tile builds to, its triangles against `MAX_TILE_TRIANGLES`, from
/// the cache's tiles under `VFS_TILE_DIR` (a cache generation's `14` directory). For sizing what a
/// building may add. Each tile alone, on flat ground at sea level.
#[test]
#[ignore = "reads a local tile cache"]
fn measure_the_cached_tiles() {
    let Ok(root) = std::env::var("VFS_TILE_DIR") else {
        eprintln!("set VFS_TILE_DIR to a cache generation's 14 directory");
        return;
    };
    let s = surface(0.0);
    let mut rows = Vec::new();
    let mut gpu_bytes = 0;
    // The GPU bytes of the buildings and water (vertices and indices), lamps, trees and roads.
    let mut parts = [0_usize; 4];
    // The same at far detail, and the polygons too small to build there.
    let (mut far_bytes, mut far_parts, mut far_skipped) = (0, [0_usize; 4], 0);
    for x in std::fs::read_dir(&root).unwrap().flatten() {
        let Ok(tx) = x.file_name().to_string_lossy().parse::<u32>() else { continue };
        for y in std::fs::read_dir(x.path()).unwrap().flatten() {
            let name = y.file_name().to_string_lossy().into_owned();
            let Some(Ok(ty)) = name.strip_suffix(".vft").map(str::parse::<u32>) else { continue };
            let bytes = std::fs::read(y.path()).unwrap();
            // The cache's envelope: a little-endian header length, the header, then the tile.
            let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
            let key = TileKey { z: 14, x: tx, y: ty };
            let Ok(tile) = decode_tile(key, "measure", &bytes[4 + n..]) else { continue };
            let now = Instant::now();
            let m = build_buildings(&tile, &s).unwrap();
            let (w, r, f) = m.parts.iter().fold((0, 0, 0), |(w, r, f), p| {
                (w + p.wall_triangles, r + p.roof_triangles, f + p.floor_triangles)
            });
            let plant: usize = m.parts.iter().map(|p| p.plant_triangles).sum();
            let far = crate::mesh::build_scenery_at(&tile, &[], &s, &[], crate::mesh::Detail::Far).unwrap();
            far_bytes += far.gpu_bytes();
            far_skipped += far.stats.far_skipped;
            far_parts[0] += far.vertices.len() * size_of::<BuildingVertex>() + far.indices.as_bytes().len();
            far_parts[1] += far.lamps.len() * size_of::<StreetLamp>();
            far_parts[2] += far.trees.len() * size_of::<Tree>();
            far_parts[3] += far.roads.len() * size_of::<RoadSegment>();
            let dressing = (m.stats.parapets, m.stats.plant, plant);
            gpu_bytes += m.gpu_bytes();
            let mesh = m.vertices.len() * size_of::<BuildingVertex>() + m.indices.as_bytes().len();
            parts[0] += mesh;
            parts[1] += m.lamps.len() * size_of::<StreetLamp>();
            parts[2] += m.trees.len() * size_of::<Tree>();
            parts[3] += m.roads.len() * size_of::<RoadSegment>();
            rows.push((
                m.triangles(),
                tx,
                ty,
                m.parts.len(),
                w,
                r,
                f,
                dressing,
                m.stats.limited,
                now.elapsed(),
            ));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    let total: usize = rows.iter().map(|r| r.0).sum();
    eprintln!("{} tiles, {total} triangles; the most against the cap of {MAX_TILE_TRIANGLES}:", rows.len());
    for (t, x, y, parts, w, r, f, (parapets, boxes, plant), limited, time) in rows.iter().take(12) {
        eprintln!(
            "  {x}/{y}: {t} triangles, {parts} parts, walls/roofs/floors/plant {w}/{r}/{f}/{plant}, \
             {parapets} parapets, {boxes} boxes of plant, limited {limited}, {time:?}"
        );
    }
    let (parapets, boxes) = rows.iter().fold((0, 0), |(p, b), r| (p + r.7.0, b + r.7.1));
    eprintln!(
        "in all {parapets} parapets and {boxes} boxes of plant; {:.1} MiB for the GPU",
        gpu_bytes as f64 / (1024.0 * 1024.0)
    );
    let [mesh, lamps, trees, roads] = parts.map(|b| b as f64 / (1024.0 * 1024.0));
    eprintln!(
        "of it, MiB: buildings and water {mesh:.1}, lamps {lamps:.1}, trees {trees:.1}, roads {roads:.1}"
    );
    let [mesh, lamps, trees, roads] = far_parts.map(|b| b as f64 / (1024.0 * 1024.0));
    eprintln!(
        "far off: {:.1} MiB, buildings and water {mesh:.1}, lamps {lamps:.1}, trees {trees:.1}, roads {roads:.1}; \
         {far_skipped} polygons too small to build",
        far_bytes as f64 / (1024.0 * 1024.0)
    );
}

/// Far off a tile is built with less of what a pixel can't show there (mesh.rs's `Detail::Far`):
/// a house's pitched roof is flat, halfway up it, in its roofing's colour; a shed under 40 m²
/// isn't built; a big flat roof isn't dressed; and only main roads are kept, for their traffic.
#[test]
fn far_off_a_tile_is_built_with_less() {
    use crate::mesh::{Detail, build_scenery_at};
    let s = surface(100.0);
    let mut t = tile(ring(&[(1000, 1000), (1200, 1000), (1200, 1200), (1000, 1200)]), Vec::new(), Some(40.0));
    houses(&mut t, 1500, 1580, 1500);
    // A shed some 5 m square.
    t.buildings.push(VectorFeature {
        id: None,
        ordinal: t.buildings.len() as u32,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(1700, 1700), (1700, 1712), (1712, 1712), (1712, 1700)]),
            holes: Vec::new(),
        }]),
        attributes: Building { render_height: Some(3.0), ..Building::default() },
    });
    road(&mut t, "minor", &[(500, 2500), (3500, 2500)], None);
    road(&mut t, "primary", &[(500, 3000), (3500, 3000)], None);
    let near = build_scenery_at(&t, &[], &s, &[], Detail::Near).unwrap();
    let far = build_scenery_at(&t, &[], &s, &[], Detail::Far).unwrap();
    assert_eq!((near.detail, far.detail), (Detail::Near, Detail::Far));
    // The block, three houses and the shed near; far off, all but the shed.
    assert_eq!((near.parts.len(), far.parts.len(), far.stats.far_skipped), (5, 4, 1));
    assert_eq!((near.stats.pitched, far.stats.pitched), (3, 0));
    assert_eq!((near.stats.parapets, far.stats.parapets, far.stats.plant), (1, 0, 0));
    assert!(near.stats.plant > 0);
    assert!(far.triangles() < near.triangles(), "{} against {}", far.triangles(), near.triangles());
    let ranks =
        |m: &BuildingMesh| m.roads.iter().map(RoadSegment::rank).collect::<std::collections::BTreeSet<_>>();
    assert!(ranks(&near).iter().any(|&r| r < 4), "{:?}", ranks(&near));
    assert!(!far.roads.is_empty() && ranks(&far).iter().all(|&r| r >= 4), "{:?}", ranks(&far));
    // The houses' triangles, by where they lie, with their heights over the ground.
    let up = near.centre.normalize();
    let house = |m: &BuildingMesh| -> Vec<([f64; 3], [u8; 4], bool)> {
        m.triangle_vertices()
            .filter(|tri| {
                let c = xy(m, tri.map(|v| world_position(m, &v)).into_iter().sum::<DVec3>() / 3.0);
                (1495.0..1605.0).contains(&c.x) && (1495.0..1525.0).contains(&c.y)
            })
            .map(|tri| {
                let h = tri.map(|v| {
                    let ll = from_ecef(world_position(m, &v).to_array());
                    ll.altitude - s.geoid(ll.lat, ll.lon) - 100.0
                });
                let n = DVec3::from_array(tri[0].normal().map(f64::from));
                (h, tri[0].albedo, n.dot(up) > 0.99)
            })
            .collect()
    };
    let (near_house, far_house) = (house(&near), house(&far));
    let top = |t: &[([f64; 3], [u8; 4], bool)]| t.iter().flat_map(|x| x.0).fold(0.0_f64, f64::max);
    // Near, the ridge at 6 m and sloping faces; far off, a flat roof a little under it.
    assert!((top(&near_house) - 6.0).abs() < 0.05, "{}", top(&near_house));
    assert!(near_house.iter().all(|x| !x.2 || x.0.iter().all(|h| *h < 0.05)));
    // Each house's flat roof is level, under the ridge and over its eaves (each house's own).
    let flat: Vec<_> = far_house.iter().filter(|x| x.2).collect();
    assert_eq!(flat.len(), 6);
    for x in &flat {
        assert!(x.0.iter().all(|h| (h - x.0[0]).abs() < 0.05 && *h > 3.0 && *h < 5.9), "{:?}", x.0);
    }
    assert!(top(&far_house) < 5.9);
    // In the pitched roofs' colours.
    let sloped: Vec<[u8; 3]> = near_house
        .iter()
        .filter(|x| !x.2 && x.0.iter().any(|h| *h > 5.9))
        .map(|x| [x.1[0], x.1[1], x.1[2]])
        .collect();
    assert!(flat.iter().all(|x| sloped.contains(&[x.1[0], x.1[1], x.1[2]])), "{sloped:?}");
}

/// A tile is built far off once its nearest point lies 3 km from the focus, and crosses back
/// only 300 m past that either way, so a tile on the line isn't built again and again.
#[test]
fn a_tiles_detail_turns_far_at_3_km_with_300_m_either_way() {
    use crate::mesh::{Detail, detail_for, tile_centre};
    let k = key();
    let centre = tile_centre(k);
    let (lat, lon) = geo(k, DVec2::ZERO, 1);
    let corner = DVec3::from(to_ecef(lat, lon, 0.0));
    let [_, east, _] = ned_basis(lat, lon).map(DVec3::from_array);
    let at = |nearest: f64| centre + east * (centre.distance(corner) + nearest);
    assert_eq!(detail_for(k, centre, None), Detail::Near);
    for (nearest, first, from_near, from_far) in [
        (2500.0, Detail::Near, Detail::Near, Detail::Near),
        (2850.0, Detail::Near, Detail::Near, Detail::Far),
        (3150.0, Detail::Far, Detail::Near, Detail::Far),
        (3500.0, Detail::Far, Detail::Far, Detail::Far),
    ] {
        assert_eq!(detail_for(k, at(nearest), None), first, "{nearest}");
        assert_eq!(detail_for(k, at(nearest), Some(Detail::Near)), from_near, "{nearest}");
        assert_eq!(detail_for(k, at(nearest), Some(Detail::Far)), from_far, "{nearest}");
    }
    // A far-sea tile has a builder of its own.
    let sea = TileKey { z: vfs_world::vector::FAR_SEA_ZOOM, x: k.x >> 4, y: k.y >> 4 };
    assert_eq!(detail_for(sea, at(50_000.0), None), Detail::Near);
}

/// The worker builds a tile far off at far detail and, as the focus nears it, builds it again at
/// near detail.
#[test]
fn the_worker_builds_a_tile_again_as_the_focus_crosses_its_detail() {
    use crate::mesh::{Detail, tile_centre};
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(100.0)))).unwrap();
    let centre = tile_centre(key());
    let (lat, lon) = geo(key(), DVec2::splat(0.5), 1);
    let [north, _, _] = ned_basis(lat, lon).map(DVec3::from_array);
    link.set_focus(centre + north * 20_000.0).unwrap();
    link.want([Arc::new(square())]).unwrap();
    let far = await_mesh(&link, |m| m.detail == Detail::Far);
    link.set_focus(centre).unwrap();
    let near = await_mesh(&link, |m| m.detail == Detail::Near);
    assert_eq!((far.parts.len(), near.parts.len()), (1, 1));
    link.shutdown();
}

/// Tall buildings and large tall landmarks (`casts_coarse_shadow`) are laid out in `0..low_first`,
/// ahead of lower buildings (`low_first..water_first`) and water (`water_first..element_count()`),
/// with each part's `first_index` tracking its moved elements.
#[test]
fn tall_buildings_precede_low_buildings_before_water() {
    use crate::mesh::{BIG_BOX_SHADOW_HEIGHT_M, TALL_SHADOW_HEIGHT_M, casts_coarse_shadow};
    let s = surface(100.0);
    // At z14 near KBOS (~42.36° N), 1 tile unit ≈ 0.44 m; 250 units ≈ 110 m (> 12 000 m²).
    let mut t = tile(ring(&[(200, 200), (225, 200), (225, 225), (200, 225)]), Vec::new(), Some(6.0));
    t.buildings = vec![
        // Low house (~10x10 m, 6 m tall)
        VectorFeature {
            id: Some(1),
            ordinal: 0,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(200, 200), (225, 200), (225, 225), (200, 225)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(6.0), ..Building::default() },
        },
        // Tall tower (~44x44 m, 40 m tall) -> tall
        VectorFeature {
            id: Some(2),
            ordinal: 1,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(500, 500), (600, 500), (600, 600), (500, 600)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(40.0), ..Building::default() },
        },
        // Low big box (~110x110 m > 5000 m², 8 m tall < BIG_BOX_SHADOW_HEIGHT_M) -> low
        VectorFeature {
            id: Some(3),
            ordinal: 2,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(1000, 1000), (1250, 1000), (1250, 1250), (1000, 1250)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(8.0), ..Building::default() },
        },
        // Tall big box (~110x110 m > 5000 m², 15 m tall >= BIG_BOX_SHADOW_HEIGHT_M) -> tall
        VectorFeature {
            id: Some(4),
            ordinal: 3,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(1600, 1600), (1850, 1600), (1850, 1850), (1600, 1850)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(15.0), ..Building::default() },
        },
        // Another low house (~10x10 m, 9 m tall) -> low
        VectorFeature {
            id: Some(5),
            ordinal: 4,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon {
                exterior: ring(&[(2400, 2400), (2425, 2400), (2425, 2425), (2400, 2425)]),
                holes: Vec::new(),
            }]),
            attributes: Building { render_height: Some(9.0), ..Building::default() },
        },
    ];
    t.water = vec![VectorFeature {
        id: Some(10),
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(3000, 3000), (3400, 3000), (3400, 3400), (3000, 3400)]),
            holes: Vec::new(),
        }]),
        attributes: Water { class: Some("lake".into()), ..Water::default() },
    }];
    assert!(casts_coarse_shadow(TALL_SHADOW_HEIGHT_M, 100.0));
    assert!(!casts_coarse_shadow(TALL_SHADOW_HEIGHT_M - 0.1, 100.0));
    assert!(casts_coarse_shadow(BIG_BOX_SHADOW_HEIGHT_M, 5_000.0));
    assert!(!casts_coarse_shadow(BIG_BOX_SHADOW_HEIGHT_M - 0.1, 10_000.0));

    let m = build_buildings(&t, &s).unwrap();
    assert_eq!(m.parts.len(), 5);
    assert!(m.low_first > 0 && m.low_first < m.water_first && m.water_first < m.element_count());
    assert_eq!(m.low_first % 3, 0);
    assert_eq!(m.water_first % 3, 0);
    let mut tall_expected = 0_usize;
    let mut low_expected = 0_usize;
    for part in &m.parts {
        let len =
            3 * (part.roof_triangles + part.floor_triangles + part.wall_triangles + part.plant_triangles);
        let expect_tall = matches!(part.feature_id, Some(2 | 4));
        if expect_tall {
            assert!(
                part.first_index + len <= m.low_first,
                "tall part {:?} ({}..{}) outside 0..{}",
                part.feature_id,
                part.first_index,
                part.first_index + len,
                m.low_first
            );
            tall_expected += len;
        } else {
            assert!(
                part.first_index >= m.low_first && part.first_index + len <= m.water_first,
                "low part {:?} ({}..{}) outside {}..{}",
                part.feature_id,
                part.first_index,
                part.first_index + len,
                m.low_first,
                m.water_first
            );
            low_expected += len;
        }
    }
    assert_eq!(m.low_first, tall_expected);
    assert_eq!(m.water_first, tall_expected + low_expected);
    for i in 0..m.element_count() {
        let v = m.vertices[m.indices.at(i)];
        assert_eq!(v.material() == WATER || v.material() == SURF, i >= m.water_first);
    }

    // All-low tile: low_first == 0.
    let low_only = tile(ring(&[(200, 200), (225, 200), (225, 225), (200, 225)]), Vec::new(), Some(6.0));
    let m_low = build_buildings(&low_only, &s).unwrap();
    assert_eq!(m_low.low_first, 0);
    assert!(m_low.water_first > 0);

    // All-tall tile (no bridges or piers): low_first == water_first.
    let tall_only = tile(ring(&[(500, 500), (600, 500), (600, 600), (500, 600)]), Vec::new(), Some(40.0));
    let m_tall = build_buildings(&tall_only, &s).unwrap();
    assert_eq!(m_tall.low_first, m_tall.water_first);
    assert!(m_tall.low_first > 0);

    // Far-sea tile: low_first == 0.
    t.buildings.clear();
    let m_empty = build_buildings(&t, &s).unwrap();
    assert_eq!((m_empty.low_first, m_empty.water_first), (0, 0));
}

/// `c0` (fine texels) admits every tile with buildings (`tall_only == false`); `c1` (medium
/// texels) admits only tiles with tall buildings (`tall_only == true`), skipping low-only tiles;
/// `c2` (coarse texels) admits none.
#[test]
fn coarse_cascade_skips_low_only_tiles_and_keeps_all_in_c0() {
    use vfs_render::{Capture, CascadeViews, FrameView, GeometryPass};
    let Some(mut capture) = Capture::for_test(64, 64) else {
        return;
    };
    let s = surface(100.0);
    let tall_key = key();
    let low_key = TileKey { x: tall_key.x + 1, ..tall_key };
    let tall_tile =
        tile(ring(&[(1000, 1000), (1100, 1000), (1100, 1100), (1000, 1100)]), Vec::new(), Some(40.0));
    let mut low_tile =
        tile(ring(&[(1000, 1000), (1030, 1000), (1030, 1030), (1000, 1030)]), Vec::new(), Some(6.0));
    low_tile.key = low_key;

    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s))).unwrap();
    let view_layout = capture.renderer_mut().view_layout().clone();
    let mut pass = Buildings::new(capture.gpu(), &view_layout, Arc::clone(&link));
    let eye = crate::mesh::tile_centre(tall_key);
    let view = FrameView {
        eye_ecef: eye,
        view_proj: glam::Mat4::IDENTITY,
        sun_ecef: glam::Vec3::Z,
        frame: 0,
        viewport: (64, 64),
        output: (64, 64),
        fov_y: 1.0,
        // Ortho matrices scaling world metres to [-1, 1] well inside every cascade, with
        // representative c0 / c1 / c2 texel sizes.
        cascades: Some(CascadeViews {
            matrices: [glam::Mat4::from_scale(glam::Vec3::splat(1e-5)); 3],
            texels: [1.2, 7.1, 23.0],
        }),
        dt: 1.0 / 60.0,
    };
    link.want([Arc::new(tall_tile), Arc::new(low_tile)]).unwrap();
    let start = Instant::now();
    while pass.resident_keys().len() < 2 {
        pass.prepare(capture.gpu(), &view);
        assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
        std::thread::yield_now();
    }
    pass.prepare(capture.gpu(), &view);
    assert_eq!(pass.shadow_casters(0), (false, vec![tall_key, low_key]));
    assert_eq!(pass.shadow_casters(1), (true, vec![tall_key]));
    assert_eq!(pass.shadow_casters(2), (true, vec![]));
    link.shutdown();
}

/// Lowland broadleaf tiles keep the depth-only shadow pipeline in summer (`broadleaves_thin ==
/// false`) and switch to the thinning shadow pipeline in November (`broadleaves_thin == true`);
/// conifer-only tiles stay depth-only year-round.
#[test]
fn tree_shadow_keeps_depth_only_when_no_broadleaf_thins() {
    use vfs_render::{Capture, FrameView, GeometryPass};
    let Some(mut capture) = Capture::for_test(64, 64) else {
        return;
    };
    let mut check = |elevation_m: f32| -> (bool, bool) {
        let mut t = decode_tile(key(), "test", &[]).unwrap();
        wood(&mut t, (1500, 1500), (2600, 2600));
        let link = SceneryLink::new(Arc::new(WorldTerrain::new(surface(elevation_m)))).unwrap();
        let view_layout = capture.renderer_mut().view_layout().clone();
        let mut pass = Buildings::new(capture.gpu(), &view_layout, Arc::clone(&link));
        let view = FrameView {
            eye_ecef: crate::mesh::tile_centre(key()),
            view_proj: glam::Mat4::IDENTITY,
            sun_ecef: glam::Vec3::Z,
            frame: 0,
            viewport: (64, 64),
            output: (64, 64),
            fov_y: 1.0,
            cascades: None,
            dt: 1.0 / 60.0,
        };
        link.want([Arc::new(t)]).unwrap();
        let start = Instant::now();
        while pass.resident_keys().is_empty() {
            pass.prepare(capture.gpu(), &view);
            assert!(start.elapsed() < Duration::from_secs(15), "{:?}", link.status());
            std::thread::yield_now();
        }
        link.set_day_of_year(SUMMER_DAY_OF_YEAR);
        pass.prepare(capture.gpu(), &view);
        let july = pass.broadleaves_thin(key());
        link.set_day_of_year(329.0);
        pass.prepare(capture.gpu(), &view);
        let nov = pass.broadleaves_thin(key());
        link.shutdown();
        (july, nov)
    };
    // Lowland wood (100 m, 42.36°N): depth-only in July, thinning in late November.
    assert_eq!(check(100.0), (false, true));
    // High-elevation conifer-only wood (1 600 m, no water): depth-only in both July and November.
    assert_eq!(check(1600.0), (false, false));
}

/// The z14 tiles cached under `root`, as `VFS_CACHE/openfreemap/v1/<version>/14` holds them.
fn cached_tiles(root: &str) -> Vec<Arc<VectorTile>> {
    let mut tiles = Vec::new();
    for x in std::fs::read_dir(root).unwrap().flatten() {
        let Ok(tx) = x.file_name().to_string_lossy().parse::<u32>() else { continue };
        for y in std::fs::read_dir(x.path()).unwrap().flatten() {
            let name = y.file_name().to_string_lossy().into_owned();
            let Some(Ok(ty)) = name.strip_suffix(".vft").map(str::parse::<u32>) else { continue };
            let bytes = std::fs::read(y.path()).unwrap();
            let n = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
            let key = TileKey { z: 14, x: tx, y: ty };
            tiles.push(Arc::new(decode_tile(key, "cached", &bytes[4 + n..]).unwrap()));
        }
    }
    tiles.sort_by_key(|t| t.key);
    tiles
}

/// Sorts tiles from their middle outwards, as they arrive around an airport.
fn from_the_middle(tiles: &mut [Arc<VectorTile>]) {
    let count = tiles.len() as i64;
    let middle = |of: fn(TileKey) -> u32| tiles.iter().map(|t| i64::from(of(t.key))).sum::<i64>() / count;
    let (x, y) = (middle(|k| k.x), middle(|k| k.y));
    tiles.sort_by_key(|t| ((i64::from(t.key.x) - x).pow(2) + (i64::from(t.key.y) - y).pow(2), t.key));
}

/// Waits until the worker has nothing left to build, handing over each mesh it made.
fn settled(link: &SceneryLink, mut mesh: impl FnMut(BuildingMesh)) {
    loop {
        // Asked before the meshes are taken, so that the last one is.
        let done = link.status().pending == 0;
        while let Some(ready) = link.poll() {
            mesh(ready.result.unwrap());
        }
        if done {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Gates A10 to A12 of docs/design/m8-airport-buildings.md, at each airport of `VFS_AIRPORTS` ("KBOS=dir
/// KJAC=dir", each a folder as `cached_tiles` reads it), into `VFS_AIRPORTS_OUT`: how every piece of an
/// airport building was drawn, for the judge to pair up; whether every tile ends with the buildings it
/// has with all tiles at hand, whichever order they come in; and how many builds that took.
#[test]
#[ignore = "reads local tile caches"]
fn airport_buildings_in_any_order_of_arrival() {
    use std::fmt::Write as _;
    let (Ok(airports), Ok(out)) = (std::env::var("VFS_AIRPORTS"), std::env::var("VFS_AIRPORTS_OUT")) else {
        panic!("set VFS_AIRPORTS and VFS_AIRPORTS_OUT");
    };
    let s = surface(5.0);
    let mut text = String::new();
    for airport in airports.split_whitespace() {
        let (name, root) = airport.split_once('=').unwrap();
        let mut tiles = cached_tiles(root);
        let mut whole = BTreeMap::new();
        for t in &tiles {
            let around: Vec<&VectorTile> = t
                .key
                .neighbours()
                .filter_map(|k| tiles.iter().find(|o| o.key == k).map(|o| o.as_ref()))
                .collect();
            let m = build_scenery(t, &around, &s, &[]).unwrap();
            for part in &m.parts {
                let index = t.buildings.iter().position(|f| f.ordinal == part.ordinal).unwrap();
                let Some(found) = m.airside.get(&(index, part.polygon)) else { continue };
                let Geometry::Polygons(polygons) = &t.buildings[index].geometry else { unreachable!() };
                let p = polygons[part.polygon].exterior[0];
                let element = |i: usize| &m.vertices[if m.indices.is_empty() { i } else { m.indices.at(i) }];
                let (roof, plant) = (part.first_index, 3 * part.plant_triangles);
                let wall = part.first_index + 3 * (part.roof_triangles + part.floor_triangles);
                writeln!(
                    text,
                    "piece {name} {} {} {} {} {:?} {:.3} roof {:?} wall {:?} facade {} windows {:.2} plant {plant}",
                    t.key.x,
                    t.key.y,
                    p.x,
                    p.y,
                    found.kind,
                    part.height,
                    &element(roof).albedo[..3],
                    &element(wall).albedo[..3],
                    element(wall).facade(),
                    element(wall).windows(),
                )
                .unwrap();
            }
            whole.insert(t.key, m.airside);
        }
        from_the_middle(&mut tiles);
        for order in 0..6_u64 {
            if order > 0 {
                let place = |k: TileKey| {
                    let mut h = std::hash::DefaultHasher::new();
                    std::hash::Hash::hash(&(order, k), &mut h);
                    std::hash::Hasher::finish(&h)
                };
                tiles.sort_by_key(|t| (place(t.key), t.key));
            }
            let link = SceneryLink::new(Arc::new(WorldTerrain::new(s.clone()))).unwrap();
            let mut drawn = BTreeMap::new();
            for n in 1..=tiles.len() {
                link.want(tiles[..n].iter().cloned()).unwrap();
                settled(&link, |m| {
                    drawn.insert(m.key, m.airside);
                });
            }
            let wrong: Vec<_> =
                whole.iter().filter(|(k, a)| drawn.get(k) != Some(a)).map(|(k, _)| k).collect();
            let (builds, kind) =
                (link.status().builds, if order == 0 { "from the middle" } else { "shuffled" });
            writeln!(text, "order {name} {kind} tiles {} builds {builds} wrong {wrong:?}", tiles.len())
                .unwrap();
            link.shutdown();
        }
    }
    std::fs::write(out, text).unwrap();
}

/// Every cached z14 tile's mesh, for comparing two versions of the mesher: a line of digests a tile,
/// and under it, for a tile named in `VFS_MESH_TRIANGLES` ("x-y x-y"), every triangle's digest and
/// where it lies in the tile. From `VFS_TILE_DIR` as `measure_the_cached_tiles` reads it, into
/// `VFS_MESH_OUT`. Flat ground at 5 m, so that the sea stays out of it.
#[test]
#[ignore = "reads a local tile cache"]
fn dump_the_cached_tiles_meshes() {
    use std::{fmt::Write as _, hash::Hasher as _};
    let (Ok(root), Ok(out)) = (std::env::var("VFS_TILE_DIR"), std::env::var("VFS_MESH_OUT")) else {
        panic!("set VFS_TILE_DIR and VFS_MESH_OUT");
    };
    let digest = |bytes: &[u8]| {
        let mut h = std::hash::DefaultHasher::new();
        h.write(bytes);
        h.finish()
    };
    let named = std::env::var("VFS_MESH_TRIANGLES").unwrap_or_default();
    let s = surface(5.0);
    let tiles: BTreeMap<_, _> = cached_tiles(&root).into_iter().map(|t| ((t.key.x, t.key.y), t)).collect();
    let mut text = String::new();
    for (&(x, y), tile) in &tiles {
        let around: Vec<&VectorTile> =
            tile.key.neighbours().filter_map(|k| tiles.get(&(k.x, k.y)).map(|t| t.as_ref())).collect();
        let tile = tile.as_ref();
        // The aprons in it and in the tiles around it.
        let aprons = std::iter::once(tile)
            .chain(around.iter().copied())
            .flat_map(|t| &t.aeroways)
            .filter(|a| a.attributes.class.as_deref() == Some("apron"))
            .count();
        for detail in [crate::mesh::Detail::Near, crate::mesh::Detail::Far] {
            let m = crate::mesh::build_scenery_at(tile, &around, &s, &[], detail).unwrap();
            writeln!(
                text,
                "tile {x}-{y} {detail:?} aprons {aprons} vertices {:016x} indices {:016x} lamps {:016x} trees \
                 {:016x} roads {:016x} parts {} triangles {} bytes {} limited {}",
                digest(bytemuck::cast_slice(&m.vertices)),
                digest(m.indices.as_bytes()),
                digest(bytemuck::cast_slice(&m.lamps)),
                digest(bytemuck::cast_slice(&m.trees)),
                digest(bytemuck::cast_slice(&m.roads)),
                m.parts.len(),
                m.triangles(),
                m.gpu_bytes(),
                m.stats.limited,
            )
            .unwrap();
            if detail == crate::mesh::Detail::Near && named.split(' ').any(|t| t == format!("{x}-{y}")) {
                for t in m.triangle_vertices() {
                    let at = t.map(|v| xy(&m, world_position(&m, &v))).into_iter().sum::<DVec2>() / 3.0;
                    let id = digest(bytemuck::cast_slice(&t));
                    writeln!(text, "t {x}-{y} {id:016x} {:.1} {:.1}", at.x, at.y).unwrap();
                }
            }
        }
    }
    std::fs::write(out, text).unwrap();
}

/// How every building of the cached z14 tiles is drawn, for the gates of docs/design/m8-cut-buildings.md:
/// a line a building with its tile, feature and polygon, whether it's an airport's, its triangles and
/// their digest, whether its roof is pitched, and its colours, facade and windows; and a line a tile.
/// From `VFS_TILE_DIR` as `measure_the_cached_tiles` reads it, into `VFS_LOOKS_OUT`.
#[test]
#[ignore = "reads a local tile cache"]
fn dump_every_buildings_looks() {
    use std::{fmt::Write as _, hash::Hasher as _};
    let (Ok(root), Ok(out)) = (std::env::var("VFS_TILE_DIR"), std::env::var("VFS_LOOKS_OUT")) else {
        panic!("set VFS_TILE_DIR and VFS_LOOKS_OUT");
    };
    let s = surface(5.0);
    let tiles: BTreeMap<_, _> = cached_tiles(&root).into_iter().map(|t| (t.key, t)).collect();
    let (mut text, mut took) = (String::new(), 0);
    for (key, t) in &tiles {
        let around: Vec<&VectorTile> =
            key.neighbours().filter_map(|k| tiles.get(&k).map(|t| t.as_ref())).collect();
        let m = build_scenery(t, &around, &s, &[]).unwrap();
        took += m.build_micros;
        let (x, y, zenith) = (key.x, key.y, m.centre.normalize().as_vec3());
        writeln!(text, "tile {x} {y} triangles {} limited {}", m.triangles(), m.stats.limited).unwrap();
        for part in &m.parts {
            let index = t.buildings.iter().position(|f| f.ordinal == part.ordinal).unwrap();
            let element = |i: usize| &m.vertices[if m.indices.is_empty() { i } else { m.indices.at(i) }];
            let first = part.first_index;
            let own = 3 * (part.roof_triangles + part.floor_triangles + part.wall_triangles);
            let count = own + 3 * part.plant_triangles;
            let mut h = std::hash::DefaultHasher::new();
            (first..first + count).for_each(|i| h.write(bytemuck::bytes_of(element(i))));
            // By how each face lies: a pitched roof's gables are walls, and come in among its slopes.
            let up = |i: usize| glam::Vec3::from(element(i).normal()).dot(zenith);
            let pitched = (first..first + own).any(|i| (0.3..0.995).contains(&up(i)));
            let colour = |of: &dyn Fn(f32) -> bool| {
                (first..first + own).find(|&i| of(up(i))).map_or("none".into(), |i| {
                    let [r, g, b, _] = element(i).albedo;
                    format!("{r:02x}{g:02x}{b:02x}")
                })
            };
            writeln!(
                text,
                "b {x} {y} {} {} {} {} {:016x} {pitched} {} {} {} {:.2}",
                part.ordinal,
                part.polygon,
                m.airside.contains_key(&(index, part.polygon)),
                count / 3,
                h.finish(),
                colour(&|up| up >= 0.3),
                colour(&|up| up.abs() < 0.3),
                element(first).facade(),
                element(first).windows(),
            )
            .unwrap();
        }
    }
    writeln!(text, "took {took} us").unwrap();
    std::fs::write(out, text).unwrap();
}

/// What each cached z14 tile of `VFS_TILE_DIR` draws and leaves out for want of room, into
/// `VFS_FULL_OUT`, for the gates of docs/design/m8-full-tiles.md: a line a mesh with its counts, and
/// the counts of the same tile without its buildings; then a line for each building part drawn
/// (`d`) and each left out that a tile with room draws (`o`), with the ground it stands on, m^2, an
/// airport building's the whole's, its box in the tile's 4 096ths, the height it starts at and its
/// top's. Flat ground at 5 m.
#[test]
#[ignore = "reads a local tile cache"]
fn list_what_the_cached_tiles_leave_out() {
    use std::fmt::Write as _;
    let (Ok(root), Ok(out)) = (std::env::var("VFS_TILE_DIR"), std::env::var("VFS_FULL_OUT")) else {
        panic!("set VFS_TILE_DIR and VFS_FULL_OUT");
    };
    let s = surface(5.0);
    let tiles: BTreeMap<_, _> = cached_tiles(&root).into_iter().map(|t| (t.key, t)).collect();
    let mut text = String::new();
    for (mut bare, (key, tile)) in cached_tiles(&root).into_iter().zip(&tiles) {
        let around: Vec<&VectorTile> =
            key.neighbours().filter_map(|k| tiles.get(&k).map(|t| t.as_ref())).collect();
        let build =
            |t: &VectorTile, detail| crate::mesh::build_scenery_at(t, &around, &s, &[], detail).unwrap();
        let name = format!("{}-{}", key.x, key.y);
        let bare = Arc::get_mut(&mut bare).unwrap();
        let buildings = std::mem::take(&mut bare.buildings);
        let details = [crate::mesh::Detail::Near, crate::mesh::Detail::Far];
        let meshes = details.map(|d| build(tile, d));
        // In runs of 500 parts nothing is short of room.
        let mut drawable = [(); 2].map(|()| BTreeMap::new());
        for mut f in buildings.into_iter().filter(|_| meshes.iter().any(|m| m.stats.limited > 0)) {
            let Geometry::Polygons(polygons) = &mut f.geometry else { continue };
            let mut polygons = std::mem::take(polygons);
            let mut few = decode_tile(*key, "run", &[]).unwrap();
            few.buildings.push(f);
            let mut first = 0;
            while !polygons.is_empty() {
                let run: Vec<_> = polygons.drain(..polygons.len().min(500)).collect();
                let count = run.len();
                few.buildings[0].geometry = Geometry::Polygons(run);
                for (detail, drawable) in details.into_iter().zip(&mut drawable) {
                    let m = build(&few, detail);
                    assert_eq!(m.stats.limited, 0);
                    drawable.extend(
                        m.parts.iter().map(|p| ((p.ordinal, first + p.polygon), (p.min_height, p.height))),
                    );
                }
                first += count;
            }
        }
        for ((detail, m), drawable) in details.into_iter().zip(&meshes).zip(&drawable) {
            let b = build(bare, detail);
            let triangles: usize = (m.parts.iter())
                .map(|p| p.roof_triangles + p.floor_triangles + p.wall_triangles + p.plant_triangles)
                .sum();
            writeln!(
                text,
                "mesh {name} {detail:?} parts {} invalid {} limited {} triangles {} buildings {triangles} water {} {} \
                 quays {} {} piers {} {} decks {} {}",
                m.parts.len(),
                m.stats.invalid,
                m.stats.limited,
                m.triangles(),
                m.stats.water,
                b.stats.water,
                m.stats.quays,
                b.stats.quays,
                m.stats.piers,
                b.stats.piers,
                m.stats.decks,
                b.stats.decks,
            )
            .unwrap();
            let drawn: BTreeMap<_, _> =
                m.parts.iter().map(|p| ((p.ordinal, p.polygon), (p.min_height, p.height))).collect();
            let metres = 40_075_016.686 * crate::mesh::geo(*key, DVec2::splat(0.5), 1).0.cos() / 16384.0;
            for (index, f) in tile.buildings.iter().enumerate() {
                let Geometry::Polygons(polygons) = &f.geometry else { continue };
                for (part, p) in polygons.iter().enumerate() {
                    let at = (f.ordinal, part);
                    let (what, (starts, top)) = match (drawn.get(&at), drawable.get(&at)) {
                        (Some(&heights), _) => ('d', heights),
                        (None, Some(&heights)) => ('o', heights),
                        (None, None) => continue,
                    };
                    let ring = |r: &Vec<Point>| -> f64 {
                        (r.iter().zip(r.iter().cycle().skip(1)))
                            .map(|(a, b)| f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y))
                            .sum::<f64>()
                            .abs()
                            / 2.0
                    };
                    let units = ring(&p.exterior) - p.holes.iter().map(ring).sum::<f64>();
                    let own = units * (metres / f64::from(f.extent)).powi(2);
                    let ground = m.airside.get(&(index, part)).map_or(own, |a| a.area_m2);
                    let to = |v: i32| i64::from(v) * 4096 / i64::from(f.extent);
                    let (xs, ys) =
                        (|| p.exterior.iter().map(|p| to(p.x)), || p.exterior.iter().map(|p| to(p.y)));
                    let [x0, x1] = [xs().min().unwrap(), xs().max().unwrap()];
                    let [y0, y1] = [ys().min().unwrap(), ys().max().unwrap()];
                    writeln!(
                        text,
                        "{what} {name} {detail:?} {}-{part} {ground:.4} {x0} {y0} {x1} {y1} {starts} {top}",
                        f.ordinal
                    )
                    .unwrap();
                }
            }
        }
    }
    std::fs::write(out, text).unwrap();
}

/// How long the cached z14 tiles of `VFS_TILE_DIR` take to mesh, the least of five rounds, and how many
/// builds the worker makes of them, arriving all at once and one by one from the middle outwards, each
/// settled before the next. For comparing two versions.
#[test]
#[ignore = "reads a local tile cache, and times it: in release, with nothing else running"]
fn time_and_count_the_cached_tiles_builds() {
    let root = std::env::var("VFS_TILE_DIR").expect("set VFS_TILE_DIR");
    let mut tiles = cached_tiles(&root);
    from_the_middle(&mut tiles);
    let s = surface(5.0);
    let round = || {
        let now = Instant::now();
        for t in &tiles {
            let around: Vec<&VectorTile> = t
                .key
                .neighbours()
                .filter_map(|k| tiles.iter().find(|o| o.key == k).map(|o| o.as_ref()))
                .collect();
            std::hint::black_box(build_scenery(t, &around, &s, &[]).unwrap());
        }
        now.elapsed()
    };
    let rounds: Vec<Duration> = (0..5).map(|_| round()).collect();
    eprintln!(
        "{} tiles, meshed in {:?} at least, rounds {rounds:?}",
        tiles.len(),
        rounds.iter().min().unwrap()
    );
    let settle = |link: &SceneryLink| {
        settled(link, |_| ());
        link.status().builds
    };
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s.clone()))).unwrap();
    link.want(tiles.iter().cloned()).unwrap();
    eprintln!("all at once: {} builds", settle(&link));
    link.shutdown();
    let link = SceneryLink::new(Arc::new(WorldTerrain::new(s.clone()))).unwrap();
    for n in 1..=tiles.len() {
        link.want(tiles[..n].iter().cloned()).unwrap();
        settle(&link);
    }
    eprintln!("one by one: {} builds", settle(&link));
    link.shutdown();
}

/// A tile of `houses` round sheds of some 80 m² each, then one hall of 40 000 m², last in the map's
/// order, and a pond.
fn crowded(houses: usize) -> VectorTile {
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    let mut building = |exterior: Vec<Point>| {
        t.buildings.push(VectorFeature {
            id: None,
            ordinal: t.buildings.len() as u32,
            extent: 4096,
            geometry: Geometry::Polygons(vec![Polygon { exterior, holes: Vec::new() }]),
            attributes: Building { render_height: Some(8.0), ..Building::default() },
        });
    };
    for i in 0..houses {
        let (x, y) = (100 + 30 * (i % 100) as i32, 100 + 30 * (i / 100) as i32);
        building(
            (0..32)
                .map(|k| {
                    let a = f64::from(k) * std::f64::consts::TAU / 32.0;
                    Point { x: x + (11.0 * a.cos()).round() as i32, y: y - (11.0 * a.sin()).round() as i32 }
                })
                .collect(),
        );
    }
    building(ring(&[(3300, 3300), (3700, 3300), (3700, 3700), (3300, 3700)]));
    river(&mut t, (3300, 200), (3900, 900));
    t
}

/// The smallest is by volume: a slim tower outlasts the sheds round it that cover more ground, and
/// the podium under a tower outlasts them too, small as it is (docs/design/m8-full-tiles.md).
#[test]
fn a_full_tile_keeps_its_slim_towers_and_what_they_stand_on() {
    let s = surface(10.0);
    let mut t = crowded(6000);
    let first = t.buildings.len() as u32;
    let mut square = |(x, y): (i32, i32), half: i32, from: f64, to: f64| {
        let at = [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(i, j)| (x + i, y + j));
        let mut b = tile(ring(&at), Vec::new(), Some(to)).buildings.remove(0);
        b.ordinal = t.buildings.len() as u32;
        b.attributes.render_min_height = Some(from);
        t.buildings.push(b);
    };
    // A tower of some 30 m² and 60 m; a podium of 54 m² and 5 m with such a tower on it, listed
    // after it; and a shed of the podium's own size.
    square((3300, 2000), 6, 0.0, 60.0);
    square((3400, 2000), 6, 5.0, 60.0);
    square((3400, 2000), 8, 0.0, 5.0);
    square((3500, 2000), 8, 0.0, 5.0);
    let m = build_buildings(&t, &s).unwrap();
    assert!(m.stats.limited > 1000 && m.stats.invalid == 0, "{:?}", m.stats);
    let kept: Vec<u32> =
        m.parts.iter().map(|p| p.ordinal).filter(|&o| o >= first).map(|o| o - first).collect();
    assert_eq!(kept, [0, 1, 2]);
    assert!(m.parts.iter().any(|p| p.ordinal < first - 1), "no shed is left");

    // Nothing but podiums with towers on them, all alike, a wider roof on each tower. There's room
    // for no roof and not for every tower, and none is left hanging.
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    for i in 0..6000 {
        let (x, y) = (50 + 50 * (i % 80), 50 + 50 * (i / 80));
        for (half, from, to) in [(9, 40.0, 44.0), (6, 5.0, 40.0), (8, 0.0, 5.0)] {
            let at =
                [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(i, j)| (x + i, y + j));
            let mut b = tile(ring(&at), Vec::new(), Some(to)).buildings.remove(0);
            b.ordinal = t.buildings.len() as u32;
            b.attributes.render_min_height = Some(from);
            t.buildings.push(b);
        }
    }
    let m = build_buildings(&t, &s).unwrap();
    let drawn: std::collections::BTreeSet<u32> = m.parts.iter().map(|p| p.ordinal).collect();
    assert!((6100..11_900).contains(&m.stats.limited) && m.stats.invalid == 0, "{:?}", m.stats);
    for o in &drawn {
        assert!(o % 3 == 2 || drawn.contains(&(o + 1)), "{o} hangs");
    }
}

#[test]
fn a_leaning_stack_in_a_full_tile_does_not_hang() {
    let s = surface(10.0);
    let mut t = decode_tile(key(), "test", &[]).unwrap();
    for i in 0..6000 {
        let (x, y) = (50 + 50 * (i % 80), 50 + 50 * (i / 80));
        // The top, the middle and the base, each one's middle in the next one's box and not in the last's.
        for (x0, x1, half, from, to) in
            [(16, 26, 5, 40.0, 100.0), (8, 22, 7, 5.0, 40.0), (0, 20, 10, 0.0, 5.0)]
        {
            let at = [(x + x0, y - half), (x + x1, y - half), (x + x1, y + half), (x + x0, y + half)];
            let mut b = tile(ring(&at), Vec::new(), Some(to)).buildings.remove(0);
            b.ordinal = t.buildings.len() as u32;
            b.attributes.render_min_height = Some(from);
            t.buildings.push(b);
        }
    }
    let m = build_buildings(&t, &s).unwrap();
    let drawn: std::collections::BTreeSet<u32> = m.parts.iter().map(|p| p.ordinal).collect();
    let hang = drawn.iter().filter(|&&o| o % 3 != 2 && !drawn.contains(&(o + 1))).count();
    println!("limited {}, drawn {}, hanging {hang}", m.stats.limited, drawn.len());
    assert_eq!(hang, 0);
}

/// A full tile keeps the buildings its edges cut, however small, and what carries one: the tile beyond
/// may have room for its half.
#[test]
fn a_full_tile_keeps_what_its_edges_cut() {
    let s = surface(10.0);
    let mut t = crowded(6000);
    let first = t.buildings.len() as u32;
    let mut square = |(x, y): (i32, i32), half: i32, from: f64, to: f64| {
        let at = [(-half, -half), (half, -half), (half, half), (-half, half)].map(|(i, j)| (x + i, y + j));
        let mut b = tile(ring(&at), Vec::new(), Some(to)).buildings.remove(0);
        b.ordinal = t.buildings.len() as u32;
        b.attributes.render_min_height = Some(from);
        t.buildings.push(b);
    };
    // Huts of some 7 m² over each edge and by none; and a roof over the south edge with its post, which
    // stands wholly inside.
    for at in [(0, 2000), (4096, 2000), (2000, 0), (2000, 4096), (3500, 2000)] {
        square(at, 3, 0.0, 3.0);
    }
    square((3000, 4090), 8, 3.0, 4.0);
    square((3000, 4090), 3, 0.0, 3.0);
    let m = build_buildings(&t, &s).unwrap();
    assert!(m.stats.limited > 1000 && m.stats.invalid == 0, "{:?}", m.stats);
    let kept: Vec<u32> =
        m.parts.iter().map(|p| p.ordinal).filter(|&o| o >= first).map(|o| o - first).collect();
    assert_eq!(kept, [0, 1, 2, 3, 5, 6]);
}

/// Where a tile's buildings don't all fit, the smallest are left out, whatever their order in the
/// map, and the water still has its room (docs/design/m8-full-tiles.md).
#[test]
fn a_full_tile_leaves_out_its_smallest_buildings_and_keeps_its_water() {
    let s = surface(10.0);
    let few = crowded(1);
    let m = build_buildings(&few, &s).unwrap();
    let shed = m.parts[0].roof_triangles + m.parts[0].floor_triangles + m.parts[0].wall_triangles;
    let hall = m.water_first / 3 - shed;
    let water = m.stats.water;
    assert!(water > 0 && m.parts.len() == 2, "{:?}", m.stats);
    let room = MAX_TILE_TRIANGLES - 8_192;

    // As many sheds as fit beside the hall: nothing is left out.
    let fit = (room - hall) / shed;
    let m = build_buildings(&crowded(fit), &s).unwrap();
    assert_eq!((m.stats.buildings, m.stats.limited, m.stats.water), (fit + 1, 0, water));

    // Twice as many: the hall stays, last in the map as it is, and the pond.
    let m = build_buildings(&crowded(2 * fit), &s).unwrap();
    assert!(m.parts.iter().any(|p| p.ordinal as usize == 2 * fit), "the hall is gone");
    assert_eq!((m.stats.buildings + m.stats.limited, m.stats.invalid), (2 * fit + 1, 0));
    assert_eq!((m.stats.polygons, m.stats.water), (m.parts.len(), water));
    // No more than they may keep, and not one shed fewer than fits.
    assert!((room - shed + 1..=room).contains(&(m.water_first / 3)), "{} of {room}", m.water_first / 3);
    // Each part's triangles are still where the part says.
    let mut at = 0;
    let mut parts: Vec<_> = m.parts.iter().collect();
    parts.sort_by_key(|p| p.first_index);
    for p in parts {
        assert_eq!(p.first_index, at);
        at += 3 * (p.roof_triangles + p.floor_triangles + p.wall_triangles + p.plant_triangles);
    }
    assert_eq!(at, m.water_first);

    // More corners than four tiles may have: the pond is still there.
    let m = build_buildings(&crowded(4 * MAX_TILE_FOOTPRINT_VERTICES / 32 + 100), &s).unwrap();
    assert!(m.stats.limited > 100 && m.stats.water == water, "{:?}", m.stats);

    // 62 m² of a hangar of 870, less than a shed: it ranks as the whole hangar, most of which stands
    // in the next tile beside its apron, or half of it would be missing.
    let east = TileKey { x: key().x + 1, ..key() };
    let mut next = tile(ring(&[(-64, 3100), (1100, 3100), (1100, 3104), (-64, 3104)]), Vec::new(), Some(5.0));
    next.key = east;
    next.aeroways.push(VectorFeature {
        id: None,
        ordinal: 0,
        extent: 4096,
        geometry: Geometry::Polygons(vec![Polygon {
            exterior: ring(&[(1120, 2900), (1400, 2900), (1400, 3300), (1120, 3300)]),
            holes: Vec::new(),
        }]),
        attributes: vfs_world::vector::Aeroway { class: Some("apron".into()), reference: None },
    });
    let mut t = crowded(2 * fit);
    let ordinal = t.buildings.len() as u32;
    let piece = tile(ring(&[(4080, 3100), (4160, 3100), (4160, 3104), (4080, 3104)]), Vec::new(), Some(5.0));
    t.buildings.extend(piece.buildings.into_iter().map(|b| VectorFeature { ordinal, ..b }));
    let m = build_scenery(&t, &[&next], &s, &[]).unwrap();
    assert!(m.airside.len() == 1 && m.stats.limited > 0, "{:?}", m.stats);
    assert!(m.parts.iter().any(|p| p.ordinal == ordinal), "the hangar's piece is gone");
}
