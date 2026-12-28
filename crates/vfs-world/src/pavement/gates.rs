//! M8 part 5's gates (`docs/design/m8-pavement.md`) on KJAC's fixture tiles: the generated layout
//! against the bake (gates 1, 2 and 5), determinism (3), the index (7), the layout's identity (9,
//! its hash part) and the height rule from the airport table (10).
//!
//! The ignored tests at the end read other airports' tiles from the directory in
//! `VFS_PAVEMENT_TILES`, one folder an airport (`KBOS/4958_6057.pbf` and so on), all of the
//! generation in `VFS_PAVEMENT_GENERATION`: gate 4 at KBOS, gate 5 and the counts at each airport,
//! and gate 7 at KBOS and RJTT. The lead runs them before each review request.
use super::generate::{Config, area, generate_with};
use super::*;
use crate::{
    SurfaceSnapshot,
    airports::find_airport,
    geoid::Geoid,
    tiles::{CONTACT_ZOOM, TILE_SIZE, TerrainTile, TileKey, mercator_u, mercator_v},
    vector::{Geometry as TileGeometry, VectorTile, decode_tile},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
    time::Instant,
};
use vfs_core::types::{TerrainSampler, TerrainSurface};

/// The fixtures' generation: OpenFreeMap's `planet/20261122_124456_pt`, by the app's fingerprint.
const GENERATION: &str = "0d6c0060f370a3cceb3a155ca10c9b107a843e26e23174bc73174d1f31b7a45d";
const EDGE: f64 = 0.75;

fn geoid() -> Arc<Geoid> {
    static GEOID: OnceLock<Arc<Geoid>> = OnceLock::new();
    Arc::clone(GEOID.get_or_init(|| {
        Arc::new(Geoid::parse_pgm(include_bytes!("../../../../public/assets/geoid-egm96-15.pgm")).unwrap())
    }))
}
fn surface(height: f32) -> SurfaceSnapshot {
    let mut s = SurfaceSnapshot::new(geoid());
    s.insert_tile(Arc::new(
        TerrainTile::from_heights(TileKey::new(0, 0, 0).unwrap(), vec![height; TILE_SIZE * TILE_SIZE])
            .unwrap(),
    ))
    .unwrap();
    s
}
fn kjac() -> Airport {
    find_airport("KJAC").unwrap()
}
fn fixture_tiles() -> Vec<VectorTile> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/vector/kjac");
    area(&kjac())
        .unwrap()
        .into_iter()
        .map(|k| {
            decode_tile(k, GENERATION, &std::fs::read(format!("{dir}/14-{}-{}.pbf", k.x, k.y)).unwrap())
                .unwrap()
        })
        .collect()
}
fn generated(airport: &Airport, tiles: &[VectorTile]) -> GeneratedPavement {
    generate(airport, &tiles.iter().collect::<Vec<_>>()).unwrap()
}
fn sha(bytes: &str) -> String {
    format!("{:x}", Sha256::digest(bytes.as_bytes()))
}

/// One feature of a layout, in metres east and north of the airport's reference point.
struct Outline {
    reference: Option<String>,
    /// Centrelines, or rings (closed, the outer first).
    lines: Vec<Vec<Point>>,
    polygon: bool,
}
/// A layout's features by (type, id), every part's lines together.
fn outlines(json: &str, airport: &Airport) -> BTreeMap<(String, u64), Outline> {
    let metres = metres_per_radian(airport.lat);
    let local = |p: &serde_json::Value| -> Point {
        let (lat, lon) = (p[0].as_f64().unwrap() * DEG, p[1].as_f64().unwrap() * DEG);
        [(lon - airport.lon) * metres[1], (lat - airport.lat) * metres[0]]
    };
    let data: serde_json::Value = serde_json::from_str(json).unwrap();
    let mut out: BTreeMap<(String, u64), Outline> = BTreeMap::new();
    for f in data["features"].as_array().unwrap() {
        let s = &f["source"];
        let key = (s["type"].as_str().unwrap().to_owned(), s["id"].as_u64().unwrap());
        let reference = s["tags"].get("ref").map(|r| r.as_str().unwrap().to_owned());
        let g = &f["geometry"];
        let polygon = g["kind"] == "polygon";
        let lines: Vec<Vec<Point>> = if polygon {
            g["rings"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r.as_array().unwrap().iter().map(local).collect())
                .collect()
        } else {
            vec![g["points"].as_array().unwrap().iter().map(local).collect()]
        };
        let entry =
            out.entry(key).or_insert(Outline { reference: reference.clone(), lines: Vec::new(), polygon });
        assert_eq!((&entry.reference, entry.polygon), (&reference, polygon));
        entry.lines.extend(lines);
    }
    out
}
/// The farthest any point of `a`'s lines lies from `b`'s, m, sampled every 2 cm (so within 1 cm).
fn directed_hausdorff(a: &[Vec<Point>], b: &[Vec<Point>]) -> f64 {
    let nearest = |p: Point| {
        b.iter()
            .flat_map(|l| l.windows(2))
            .map(|e| segment_distance(p, e[0], e[1]))
            .fold(f64::INFINITY, f64::min)
    };
    let mut worst: f64 = 0.0;
    for e in a.iter().flat_map(|l| l.windows(2)) {
        let length = hypot(&[e[1][0] - e[0][0], e[1][1] - e[0][1]]);
        let n = (length / 0.02).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            worst =
                worst.max(nearest([e[0][0] + (e[1][0] - e[0][0]) * t, e[0][1] + (e[1][1] - e[0][1]) * t]));
        }
    }
    worst
}
fn ring_area(r: &[Point]) -> f64 {
    r.windows(2).map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1]).sum::<f64>().abs() / 2.0
}
fn ring_perimeter(r: &[Point]) -> f64 {
    r.windows(2).map(|e| hypot(&[e[1][0] - e[0][0], e[1][1] - e[0][1]])).sum()
}
fn centroid(r: &[Point]) -> Point {
    let n = (r.len() - 1) as f64;
    [
        r[..r.len() - 1].iter().map(|p| p[0]).sum::<f64>() / n,
        r[..r.len() - 1].iter().map(|p| p[1]).sum::<f64>() / n,
    ]
}

/// Gate 1: generated from the fixture tiles, KJAC's layout has the bake's 33 features with their
/// refs, every boundary within 0.75 m of the bake's both ways, and every apron ring's area within
/// 0.5 m times its perimeter.
#[test]
fn gate_1_kjac_generated_against_the_bake_geometry() {
    let a = kjac();
    let generated = generated(&a, &fixture_tiles());
    let (bake, ours) = (outlines(Pavement::KJAC, &a), outlines(generated.json(), &a));
    assert_eq!(bake.len(), 33);
    assert_eq!(bake.keys().collect::<Vec<_>>(), ours.keys().collect::<Vec<_>>());
    let mut worst = (0.0_f64, 0.0_f64);
    for (key, b) in &bake {
        let g = &ours[key];
        assert_eq!((&g.reference, g.polygon), (&b.reference, b.polygon), "{key:?}");
        let (there, back) = (directed_hausdorff(&g.lines, &b.lines), directed_hausdorff(&b.lines, &g.lines));
        assert!(there <= EDGE && back <= EDGE, "{key:?}: {there:.3} m and {back:.3} m");
        worst = (worst.0.max(there), worst.1.max(back));
        if b.polygon {
            assert_eq!(g.lines.len(), b.lines.len(), "{key:?}: rings");
            for (i, ring) in b.lines.iter().enumerate() {
                // The outer ring with the outer; each hole with the generated hole nearest it.
                let other = if i == 0 {
                    &g.lines[0]
                } else {
                    let c = centroid(ring);
                    g.lines[1..]
                        .iter()
                        .min_by(|x, y| {
                            let d = |r: &Vec<Point>| hypot(&[centroid(r)[0] - c[0], centroid(r)[1] - c[1]]);
                            d(x).total_cmp(&d(y))
                        })
                        .unwrap()
                };
                let (da, bound) = ((ring_area(other) - ring_area(ring)).abs(), 0.5 * ring_perimeter(ring));
                println!(
                    "gate 1: {key:?} ring {i}: bake {:.0} m², generated {:.0} m², |ΔA| {da:.1} m² of {bound:.1} allowed",
                    ring_area(ring),
                    ring_area(other)
                );
                assert!(da <= bound, "{key:?} ring {i}: |ΔA| {da} m² > {bound} m²");
            }
        }
    }
    println!("gate 1: farthest generated from bake {:.3} m, bake from generated {:.3} m", worst.0, worst.1);
}

/// A 2 m grid over the box holding both layouts' bounds (which reach 80 m past the pavement).
fn grid(layouts: &[&Pavement], step: f64) -> Vec<(f64, f64)> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in layouts {
        for (i, corner) in [p.bounds.lo, p.bounds.hi].into_iter().enumerate() {
            let geo = [p.origin[0] + corner[1] / p.metres[0], p.origin[1] + corner[0] / p.metres[1]];
            for k in 0..2 {
                if i == 0 {
                    lo[k] = lo[k].min(geo[k]);
                } else {
                    hi[k] = hi[k].max(geo[k]);
                }
            }
        }
    }
    let metres = layouts[0].metres;
    let n = [((hi[0] - lo[0]) * metres[0] / step) as usize, ((hi[1] - lo[1]) * metres[1] / step) as usize];
    (0..=n[0])
        .flat_map(|i| {
            (0..=n[1])
                .map(move |j| (lo[0] + i as f64 * step / metres[0], lo[1] + j as f64 * step / metres[1]))
        })
        .collect()
}
fn percentile(sorted: &[f64], q: f64) -> f64 {
    sorted.get(((sorted.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0)
}

/// Gate 2: the surface with the generated layout against the surface with the bake, on a 2 m
/// grid: the same paved class away from both layouts' edges, heights within 1e-6 m where both
/// pave, asphalt in both (inferred in the generated, explicit exactly where the bake's
/// `explicit_material` answers). The height difference off the pavement is reported.
#[test]
fn gate_2_kjac_generated_against_the_bake_physics() {
    let a = kjac();
    let json = generated(&a, &fixture_tiles()).json().to_owned();
    let (bake, ours) = (
        Arc::new(Pavement::parse(Pavement::KJAC, &a).unwrap()),
        Arc::new(Pavement::parse(&json, &a).unwrap()),
    );
    let mut with_bake = surface(1960.0);
    with_bake.set_airport_with(&a, Some(Arc::clone(&bake))).unwrap();
    let mut with_ours = surface(1960.0);
    with_ours.set_airport_with(&a, Some(Arc::clone(&ours))).unwrap();
    let mut runway_only = surface(1960.0);
    runway_only.set_runways(&a.runways).unwrap();
    let (mut away, mut both, mut explicit, mut worst_height) = (0, 0, 0, 0.0_f64);
    let mut off = Vec::new();
    for (lat, lon) in grid(&[&bake, &ours], 2.0) {
        let (db, dg) = (bake.distance(lat, lon), ours.distance(lat, lon));
        let (sb, sg) = (with_bake.sample(lat, lon), with_ours.sample(lat, lon));
        let far = |d: Option<f64>| d.is_none_or(|d| d.abs() > EDGE);
        if far(db) && far(dg) {
            away += 1;
            assert_eq!(
                (sb.surface, sb.friction.to_bits()),
                (sg.surface, sg.friction.to_bits()),
                "{lat} {lon}"
            );
        }
        let paved = |d: Option<f64>| d.is_some_and(|d| d <= 0.0);
        if paved(db) && paved(dg) {
            both += 1;
            let dh = (sb.height_msl - sg.height_msl).abs();
            worst_height = worst_height.max(dh);
            assert!(dh <= 1e-6, "{lat} {lon}: {dh} m");
            assert_eq!((sb.surface, sg.surface), (TerrainSurface::Asphalt, TerrainSurface::Asphalt));
            assert!(
                with_ours.contact_material(lat, lon).is_none(),
                "the generated layout's material is inferred"
            );
            let runway_paves = runway_only.sample(lat, lon).surface == TerrainSurface::Asphalt;
            let expected = bake.explicit_material(lat, lon).filter(|_| !runway_paves);
            let got = with_bake.contact_material(lat, lon);
            assert_eq!(got.as_ref().map(|m| m.material), expected, "{lat} {lon}");
            if let Some(m) = got {
                assert_eq!((m.material, m.inferred), (GroundMaterial::Asphalt, false));
                explicit += 1;
            }
        } else if db.is_some() || dg.is_some() {
            off.push((sb.height_msl - sg.height_msl).abs());
        }
    }
    off.sort_by(f64::total_cmp);
    println!(
        "gate 2: {away} points away from the edges agree; {both} paved in both, heights within {worst_height:e} m, \
         {explicit} of them explicit asphalt in the bake (B, B2)"
    );
    println!(
        "gate 2, reported: off the pavement |Δh| p50 {:.4} m, p99 {:.4} m, max {:.4} m over {} points",
        percentile(&off, 0.5),
        percentile(&off, 0.99),
        off.last().copied().unwrap_or(0.0),
        off.len()
    );
    assert!(away > 100_000 && both > 10_000 && explicit > 100, "{away} {both} {explicit}");
}

/// Gate 3: the same bytes from the tiles in any of these orders, and with each tile's features
/// reversed.
#[test]
fn gate_3_any_tile_order_gives_the_same_bytes() {
    let a = kjac();
    let tiles = fixture_tiles();
    let base = generated(&a, &tiles);
    let n = tiles.len();
    let mut orders: Vec<Vec<usize>> = Vec::new();
    for r in 0..n {
        let rotated: Vec<usize> = (0..n).map(|i| (i + r) % n).collect();
        orders.push(rotated.iter().rev().copied().collect());
        orders.push(rotated);
    }
    let mut seed: u64 = 0x5eed_0f0d_e5ee_d000;
    for _ in 0..64 {
        let mut order: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            order.swap(i, ((seed >> 33) % (i as u64 + 1)) as usize);
        }
        orders.push(order);
    }
    for order in &orders {
        let refs: Vec<&VectorTile> = order.iter().map(|&i| &tiles[i]).collect();
        let g = generate(&a, &refs).unwrap();
        assert_eq!((g.json(), g.hash()), (base.json(), base.hash()), "{order:?}");
    }
    let mut reversed = fixture_tiles();
    for tile in &mut reversed {
        tile.aeroways.reverse();
    }
    for order in &orders[..24] {
        let refs: Vec<&VectorTile> = order.iter().map(|&i| &reversed[i]).collect();
        assert_eq!(generate(&a, &refs).unwrap().json(), base.json(), "reversed, {order:?}");
    }
    println!("gate 3: {} orders, and 24 with the features reversed, give {}", orders.len(), base.hash());
}

/// Gate 5's rule, checked from the tiles on their own: the selected features are exactly the
/// taxiways and aprons with a vertex inside the home aerodrome, or every one in the area if
/// there is none.
fn check_selection(airport: &Airport, tiles: &[VectorTile], generated: &GeneratedPavement) -> usize {
    let world = (1u64 << 26) as f64;
    let global = |k: TileKey, x: i32, y: i32| {
        [f64::from(k.x) * 4096.0 + f64::from(x), f64::from(k.y) * 4096.0 + f64::from(y)]
    };
    let inside = |p: [f64; 2], rings: &[Vec<[f64; 2]>]| {
        let mut yes = false;
        for r in rings {
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                if (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
                {
                    yes = !yes;
                }
            }
        }
        yes
    };
    let mut aerodromes = Vec::new();
    for t in tiles {
        for f in &t.aeroways {
            if let (Some("aerodrome"), TileGeometry::Polygons(ps)) =
                (f.attributes.class.as_deref(), &f.geometry)
            {
                for p in ps {
                    aerodromes.push((
                        f.id,
                        std::iter::once(&p.exterior)
                            .chain(&p.holes)
                            .map(|r| r.iter().map(|v| global(t.key, v.x, v.y)).collect::<Vec<_>>())
                            .collect::<Vec<_>>(),
                    ));
                }
            }
        }
    }
    // The home aerodrome holds more of the runway ends than any other, at least one. A feature is
    // all its pieces, in every tile; a piece with no id is a feature of its own.
    let mut ends: Vec<[f64; 2]> = Vec::new();
    for r in &airport.runways {
        for (lat, lon) in [(r.lat, r.lon), (r.end_lat, r.end_lon)] {
            let e = [mercator_u(lon) * world, mercator_v(lat) * world];
            if !ends.contains(&e) {
                ends.push(e);
            }
        }
    }
    let feature_of = |i: usize| aerodromes[i].0.map_or((1, i as u64), |id| (0, id));
    let mut held: BTreeMap<(u8, u64), usize> = BTreeMap::new();
    for i in 0..aerodromes.len() {
        held.entry(feature_of(i)).or_insert(0);
    }
    for e in &ends {
        let mut holders: Vec<(u8, u64)> =
            (0..aerodromes.len()).filter(|&i| inside(*e, &aerodromes[i].1)).map(feature_of).collect();
        holders.sort();
        holders.dedup();
        for h in holders {
            *held.get_mut(&h).unwrap() += 1;
        }
    }
    let most = held.values().copied().max().unwrap_or(0);
    let winners: Vec<(u8, u64)> = held.iter().filter(|&(_, &n)| n == most).map(|(&f, _)| f).collect();
    let home: Vec<_> = if most > 0 && winners.len() == 1 {
        (0..aerodromes.len()).filter(|&i| feature_of(i) == winners[0]).map(|i| &aerodromes[i].1).collect()
    } else {
        Vec::new()
    };
    println!(
        "{}: aerodrome features {}, runway ends {}, held {:?}",
        airport.icao,
        held.len(),
        ends.len(),
        held.values().collect::<Vec<_>>()
    );
    assert_eq!(generated.report().aerodrome, !home.is_empty());
    let mut expected = BTreeMap::new();
    for t in tiles {
        for f in &t.aeroways {
            let Some(id) = f.id.filter(|id| matches!(id % 10, 2 | 3)) else { continue };
            let vertices: Vec<[f64; 2]> = match (f.attributes.class.as_deref(), &f.geometry) {
                (Some("taxiway"), TileGeometry::Lines(ls)) => {
                    ls.iter().flatten().map(|v| global(t.key, v.x, v.y)).collect()
                }
                (Some("apron"), TileGeometry::Polygons(ps)) => ps
                    .iter()
                    .flat_map(|p| std::iter::once(&p.exterior).chain(&p.holes).flatten())
                    .map(|v| global(t.key, v.x, v.y))
                    .collect(),
                _ => continue,
            };
            let hit = vertices.iter().any(|&v| home.iter().any(|rings| inside(v, rings)));
            *expected.entry(id).or_insert(false) |= hit;
        }
    }
    let mut want: Vec<(String, u64)> = expected
        .into_iter()
        .filter(|&(_, hit)| hit || home.is_empty())
        .map(|(id, _)| ((if id % 10 == 2 { "way" } else { "relation" }).to_owned(), id / 10))
        .collect();
    // By (type, id), as the layout orders its features.
    want.sort();
    let got: Vec<(String, u64)> = outlines(generated.json(), airport).into_keys().collect();
    assert_eq!(got, want);
    got.len()
}

/// Gate 5: KJAC's selection is the bake's 33 features, by the home aerodrome's rule.
#[test]
fn gate_5_kjac_selects_the_bake_s_features_by_the_home_aerodrome() {
    let a = kjac();
    let tiles = fixture_tiles();
    let g = generated(&a, &tiles);
    assert!(g.report().aerodrome);
    assert_eq!(check_selection(&a, &tiles, &g), 33);
    assert_eq!(
        outlines(g.json(), &a).into_keys().collect::<Vec<_>>(),
        outlines(Pavement::KJAC, &a).into_keys().collect::<Vec<_>>()
    );
}

/// Gate 7's bits, and NE1's (`docs/design/m8-nearest-edges.md`): every query gives the same bits
/// through the index and the groups of edges as over every edge of every shape.
fn check_index_bits(p: &Pavement, step: f64) -> usize {
    let mut n = 0;
    for (i, (lat, lon)) in grid(&[p], step).into_iter().enumerate() {
        let dem = if i % 13 == 0 { f64::NAN } else { 1940.0 + (i * 7 % 41) as f64 };
        assert_eq!(
            p.distance_over(lat, lon, Scan::Index).map(f64::to_bits),
            p.distance_over(lat, lon, Scan::All).map(f64::to_bits)
        );
        let paved = p.distance_over(lat, lon, Scan::All).is_some_and(|d| d <= 0.0);
        assert_eq!(p.paved(lat, lon), paved, "{lat} {lon}");
        let bits = |x: Option<Influence>| x.map(|x| (x.height.to_bits(), x.weight.to_bits(), x.paved));
        assert_eq!(
            bits(p.influence_over(lat, lon, dem, Scan::Index)),
            bits(p.influence_over(lat, lon, dem, Scan::All))
        );
        assert_eq!(
            p.explicit_material_over(lat, lon, Scan::Index),
            p.explicit_material_over(lat, lon, Scan::All)
        );
        n += 1;
    }
    n
}

/// NE2 (`docs/design/m8-nearest-edges.md`): the same bits at every airport whose tiles are all in
/// the folder `VFS_WATER_TILES` (`4958-6057.pbf` and so on), on a grid of `VFS_NE2_STEP` m.
#[test]
#[ignore = "reads airports' tiles from VFS_WATER_TILES, by hand, in release"]
fn ne2_the_nearest_edge_keeps_its_bits_at_every_airport_at_hand() {
    let dir = std::env::var("VFS_WATER_TILES").expect("VFS_WATER_TILES names the tiles' directory");
    let step = std::env::var("VFS_NE2_STEP").map_or(20.0, |s| s.parse().unwrap());
    let (mut airports, mut shapes, mut points) = (0, 0, 0);
    for a in crate::catalogue::catalogue().entries().filter_map(|e| e.airport()) {
        let Ok(keys) = area(&a) else { continue };
        let read = |k: &TileKey| std::fs::read(format!("{dir}/{}-{}.pbf", k.x, k.y)).ok();
        let Some(bytes) = keys.iter().map(read).collect::<Option<Vec<_>>>() else { continue };
        let tiles: Vec<VectorTile> =
            keys.iter().zip(&bytes).filter_map(|(k, b)| decode_tile(*k, GENERATION, b).ok()).collect();
        let Ok(layout) = generate(&a, &tiles.iter().collect::<Vec<_>>()) else { continue };
        let Ok(p) = Pavement::parse(layout.json(), &a) else { continue };
        let n = check_index_bits(&p, step);
        println!("{}: {} shapes, {n} points", a.icao, p.shapes.len());
        (airports, shapes, points) = (airports + 1, shapes + p.shapes.len(), points + n);
    }
    println!("NE2: {airports} airports, {shapes} shapes, {points} points at {step} m, no bit differs");
    assert!(airports > 0);
}

/// Gate 7, KJAC: the bake and the generated layout answer every query on gate 2's grid with the
/// same bits through the index as without it.
#[test]
fn gate_7_the_index_changes_no_bits_at_kjac() {
    let a = kjac();
    let json = generated(&a, &fixture_tiles()).json().to_owned();
    for p in [Pavement::parse(Pavement::KJAC, &a).unwrap(), Pavement::parse(&json, &a).unwrap()] {
        let n = check_index_bits(&p, 2.0);
        println!("gate 7: {n} points, {} shapes, a {} m cell", p.shapes.len(), p.index.cell);
    }
}

/// What the drawing reads of a generated layout (`PavementLayout::generated`, step 3): the same
/// validated layout the surface installs, so the bake's taxiways by name, its aprons, and its
/// centrelines on paved ground; and a layout for another airport is refused, as the surface
/// refuses it.
#[test]
fn a_generated_layout_is_drawn_from_its_own_features() {
    let a = kjac();
    let g = generated(&a, &fixture_tiles());
    let drawn = PavementLayout::generated(&a, &g).unwrap();
    let bake = PavementLayout::for_airport(&a).unwrap().unwrap();
    let names = |l: &PavementLayout| l.taxiways().iter().map(|t| t.name.clone()).collect::<BTreeSet<_>>();
    assert_eq!(names(&drawn), names(&bake));
    assert!(!drawn.aprons().is_empty() && !bake.aprons().is_empty());
    for taxiway in bake.taxiways() {
        for p in &taxiway.points {
            assert!(drawn.paved(p[0], p[1]), "{:?} at {p:?}", taxiway.name);
        }
    }
    let kbos = find_airport("KBOS").unwrap();
    assert!(PavementLayout::generated(&kbos, &g).is_err());
}

/// Gate 9, its hash part: the layout's hash changes with a tile's content hash, the generation,
/// the generator's tag and its configuration, and the surface's identity follows the layout's.
#[test]
fn gate_9_the_layout_s_hash_covers_what_it_came_from() {
    let a = kjac();
    let tiles = fixture_tiles();
    let base = generated(&a, &tiles);
    let features = |json: &str| serde_json::from_str::<serde_json::Value>(json).unwrap()["features"].clone();
    let mut hashes = vec![base.hash()];
    // A tile's content hash, with the same geometry.
    let mut changed = fixture_tiles();
    changed[5].content_hash = "0".repeat(64);
    let g = generated(&a, &changed);
    assert_eq!(features(g.json()), features(base.json()));
    hashes.push(g.hash());
    // The generation.
    let mut changed = fixture_tiles();
    for t in &mut changed {
        t.generation = "planet/20261129_000000_pt".into();
    }
    hashes.push(generated(&a, &changed).hash());
    // The configuration: the width and the material.
    let refs: Vec<&VectorTile> = tiles.iter().collect();
    for config in
        [Config { width_m: 21.0, material: "asphalt" }, Config { width_m: 20.0, material: "concrete" }]
    {
        hashes.push(generate_with(&a, &refs, &config).unwrap().hash());
    }
    assert_eq!(
        generate_with(&a, &refs, &Config { width_m: 20.0, material: "asphalt" }).unwrap().json(),
        base.json()
    );
    // The generator's tag and the height rule. The layout reads back to the same bytes; with
    // either changed its bytes differ, and the surface refuses it.
    let data: DataV2 = serde_json::from_str(base.json()).unwrap();
    assert_eq!(serde_json::to_string(&data).unwrap(), base.json());
    for change in [0, 1] {
        let mut data: DataV2 = serde_json::from_str(base.json()).unwrap();
        if change == 0 {
            data.provenance.generator = "vectorfs-pavement-generated-v2".into();
        } else {
            data.height = "runway-planes-v2".into();
        }
        let json = serde_json::to_string(&data).unwrap();
        assert!(Pavement::parse(&json, &a).is_err());
        hashes.push(sha(&json));
    }
    let distinct: std::collections::BTreeSet<&String> = hashes.iter().collect();
    assert_eq!(distinct.len(), hashes.len(), "{hashes:?}");
    // The surface's identity is the layout's: its hash, as the bake's is.
    let ours = Pavement::parse(base.json(), &a).unwrap();
    assert_eq!(ours.hash(), base.hash());
    let identity = |json: &str| {
        let mut s = surface(1960.0);
        // The replay identity pins the contact zoom's neighbourhood, which must be resident.
        let k = TileKey::at(a.lat, a.lon, CONTACT_ZOOM).unwrap();
        for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
            let key =
                TileKey::new(CONTACT_ZOOM, k.x.wrapping_add_signed(dx), k.y.wrapping_add_signed(dy)).unwrap();
            s.insert_tile(Arc::new(
                TerrainTile::from_heights(key, vec![1960.0; TILE_SIZE * TILE_SIZE]).unwrap(),
            ))
            .unwrap();
        }
        s.set_airport_with(&a, Some(Arc::new(Pavement::parse(json, &a).unwrap()))).unwrap();
        (s.patch_hash().to_owned(), s.replay_identity(a.lat, a.lon).unwrap())
    };
    let changed = generated(&a, &{
        let mut t = fixture_tiles();
        t[5].content_hash = "0".repeat(64);
        t
    });
    let (x, y) = (identity(base.json()), identity(changed.json()));
    assert!(x.0 != y.0 && x.1 != y.1);
}

/// A layout paving everything over `airport`'s runways and `margin` m past them, to read the
/// height rule's field from the airport table alone (gate 10).
fn paving_everything(airport: &Airport, lo: [f64; 2], hi: [f64; 2]) -> String {
    let ring = vec![[lo[0], lo[1]], [lo[0], hi[1]], [hi[0], hi[1]], [hi[0], lo[1]], [lo[0], lo[1]]]
        .into_iter()
        .map(|p| [p[0] / DEG, p[1] / DEG])
        .collect();
    let reason = "gate 10: the height rule's field, paved everywhere".to_owned();
    let data = DataV2 {
        schema: 2,
        airport: airport.icao.clone(),
        origin: [airport.lat / DEG, airport.lon / DEG],
        height: generate::HEIGHT_RULE.to_owned(),
        license: "ODbL-1.0".to_owned(),
        attribution: "© OpenStreetMap contributors".to_owned(),
        provenance: Provenance {
            generator: generate::GENERATOR.to_owned(),
            generation: "gate-10".to_owned(),
            tiles: area(airport)
                .unwrap()
                .into_iter()
                .map(|k| TileSource { z: k.z, x: k.x, y: k.y, sha256: "0".repeat(64) })
                .collect(),
            width_m: 20.0,
            width_reason: reason.clone(),
            material: "asphalt".to_owned(),
            material_reason: reason.clone(),
        },
        features: vec![FeatureV2 {
            source: SourceV2 {
                kind: "relation".to_owned(),
                id: 1,
                part: 0,
                tags: BTreeMap::from([("aeroway".to_owned(), "apron".to_owned())]),
            },
            material: Material { name: "asphalt".to_owned(), inferred: true, reason },
            geometry: Geometry::Polygon { rings: vec![ring] },
        }],
    };
    serde_json::to_string(&data).unwrap()
}

/// Gate 10: from the airport table alone, on a 5 m grid over the runways' bounding box and
/// 1.5 km past it, the surface's field with the height rule equals the runway-only surface bit
/// for bit where a runway's weight is 1, and elsewhere is no steeper than the note's bound.
#[test]
fn gate_10_the_height_rule_as_measured() {
    for (icao, bound) in [
        ("KJAC", 0.0065),
        ("KBOS", 0.0133),
        ("KJFK", 0.0025),
        ("KLAX", 0.0254),
        ("EGLL", 0.0021),
        ("RJTT", 0.0307),
    ] {
        let a = find_airport(icao).unwrap();
        // The emulation's frame: the runways' mean start point, metres east and north.
        let k = a.runways.len() as f64;
        let o = [
            a.runways.iter().map(|r| r.lat).sum::<f64>() / k,
            a.runways.iter().map(|r| r.lon).sum::<f64>() / k,
        ];
        let m = metres_per_radian(o[0]);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for r in &a.runways {
            for (lat, lon) in [(r.lat, r.lon), (r.end_lat, r.end_lon)] {
                let p = [(lon - o[1]) * m[1], (lat - o[0]) * m[0]];
                for i in 0..2 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        }
        let step = 5.0;
        let n =
            [((hi[0] - lo[0] + 3000.0) / step) as usize + 1, ((hi[1] - lo[1] + 3000.0) / step) as usize + 1];
        let geo = |i: usize, j: usize| {
            let (x, y) = (lo[0] - 1500.0 + step * i as f64, lo[1] - 1500.0 + step * j as f64);
            (o[0] + y / m[0], o[1] + x / m[1])
        };
        let ((s_lat, w_lon), (n_lat, e_lon)) = (geo(0, 0), geo(n[0] + 10, n[1] + 10));
        let json = paving_everything(&a, [s_lat - 50.0 / m[0], w_lon - 50.0 / m[1]], [n_lat, e_lon]);
        let base = a.runways[0].elevation as f32;
        let mut paved = surface(base);
        paved.set_airport_with(&a, Some(Arc::new(Pavement::parse(&json, &a).unwrap()))).unwrap();
        let mut runway_only = surface(base);
        runway_only.set_runways(&a.runways).unwrap();
        // Heights and runway weights on the grid and one step past it, east and north.
        let (w, h) = (n[0] + 1, n[1] + 1);
        let mut field = vec![(0.0, 0.0); w * h];
        let mut own = 0;
        for i in 0..w {
            for j in 0..h {
                let (lat, lon) = geo(i, j);
                let weight = runway_only.runway_weight(lat, lon);
                let height = paved.resolved_msl(lat, lon, CONTACT_ZOOM).unwrap();
                if weight >= 1.0 {
                    let alone = runway_only.resolved_msl(lat, lon, CONTACT_ZOOM).unwrap();
                    assert_eq!(height.to_bits(), alone.to_bits(), "{icao} at {lat} {lon}");
                    own += 1;
                }
                field[i * h + j] = (height, weight);
            }
        }
        let mut worst = (0.0_f64, 0.0_f64);
        for i in 0..n[0] {
            for j in 0..n[1] {
                let ((h0, w0), (hx, wx), (hy, wy)) =
                    (field[i * h + j], field[(i + 1) * h + j], field[i * h + j + 1]);
                let g = hypot(&[hx - h0, hy - h0]) / step;
                if w0.min(wx).min(wy) >= 1.0 {
                    worst.0 = worst.0.max(g);
                } else {
                    worst.1 = worst.1.max(g);
                }
            }
        }
        println!(
            "gate 10: {icao}: {own} points at runway weight 1 unchanged; steepest {:.2}% there, {:.2}% beyond (bound {:.2}%)",
            worst.0 * 100.0,
            worst.1 * 100.0,
            bound * 100.0
        );
        assert!(worst.1 <= bound, "{icao}: {} > {bound}", worst.1);
    }
}

/// The tiles of `icao`'s area from `VFS_PAVEMENT_TILES`, or None (with the missing keys printed)
/// where any is missing.
fn cached_tiles(icao: &str) -> Option<(Airport, Vec<VectorTile>)> {
    let dir = std::env::var("VFS_PAVEMENT_TILES").expect("VFS_PAVEMENT_TILES names the tiles' directory");
    let generation = std::env::var("VFS_PAVEMENT_GENERATION").unwrap_or_else(|_| GENERATION.to_owned());
    let a = find_airport(icao).unwrap();
    let mut tiles = Vec::new();
    let mut missing = Vec::new();
    for k in area(&a).unwrap() {
        match std::fs::read(format!("{dir}/{icao}/{}_{}.pbf", k.x, k.y)) {
            Ok(bytes) => tiles.push(decode_tile(k, &generation, &bytes).unwrap()),
            Err(_) => missing.push(format!("14/{}/{}", k.x, k.y)),
        }
    }
    if missing.is_empty() {
        Some((a, tiles))
    } else {
        println!("{icao}: not cached: {}", missing.join(" "));
        None
    }
}

/// Gate 4 at KBOS: no generated apron keeps more than 1.0 m of edge on a tile line, and every
/// taxiway comes back as one line.
#[test]
#[ignore = "reads KBOS's tiles from VFS_PAVEMENT_TILES"]
fn gate_4_kbos_seams() {
    let (a, tiles) = cached_tiles("KBOS").expect("KBOS's tiles");
    let g = generated(&a, &tiles);
    let r = g.report();
    for (feature, m) in &r.seam_edge_m {
        println!("gate 4: {feature} keeps {m:.3} m of edge on tile lines");
    }
    println!("gate 4: unjoined {:?}, doubled {}", r.unjoined, r.doubled);
    assert!(r.seam_edge_m.iter().all(|(_, m)| *m <= 1.0), "{:?}", r.seam_edge_m);
    assert!(r.unjoined.is_empty(), "{:?}", r.unjoined);
}

/// Gate 5 and the measured counts at each airport whose tiles are cached; gate 7's bits at KBOS
/// and its cost at the largest layout against KJAC's (run it in release for the cost).
#[test]
#[ignore = "reads the airports' tiles from VFS_PAVEMENT_TILES"]
fn gates_5_and_7_at_the_cached_airports() {
    let mut layouts = Vec::new();
    for icao in ["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"] {
        let Some((a, tiles)) = cached_tiles(icao) else { continue };
        let refs: Vec<&VectorTile> = tiles.iter().collect();
        let start = Instant::now();
        let g = generate(&a, &refs).unwrap();
        let time = start.elapsed();
        let selected = check_selection(&a, &tiles, &g);
        let r = g.report();
        println!(
            "{icao}: {} tiles, {selected} ids, {} features, {} vertices, aerodrome {}, skipped {}, {} ms; \
             seams {:?}, unjoined {:?}, doubled {}",
            r.tiles,
            r.features,
            r.vertices,
            r.aerodrome,
            r.skipped,
            time.as_millis(),
            r.seam_edge_m,
            r.unjoined,
            r.doubled
        );
        let p = Arc::new(Pavement::parse(g.json(), &a).unwrap());
        if icao == "KBOS" {
            println!("gate 7: KBOS {} points the same bits", check_index_bits(&p, 2.0));
        }
        let vertices = r.vertices;
        layouts.push((a, p, vertices));
    }
    // The cost: the mean time of a surface sample on each layout's own 2 m grid, KJAC's against
    // the largest layout's; the pavement's own share (`influence`) is reported beside it.
    let mean = |a: &Airport, p: &Arc<Pavement>| {
        let points = grid(&[p], 2.0);
        let mut s = surface(1950.0);
        s.set_airport_with(a, Some(Arc::clone(p))).unwrap();
        let mut sink = 0.0;
        let start = Instant::now();
        for &(lat, lon) in &points {
            sink += s.sample(lat, lon).height_msl;
        }
        let sample = start.elapsed().as_secs_f64() / points.len() as f64;
        let start = Instant::now();
        for &(lat, lon) in &points {
            sink += p.influence(lat, lon, 1950.0).map_or(0.0, |i| i.height);
        }
        let influence = start.elapsed().as_secs_f64() / points.len() as f64;
        assert!(sink.is_finite());
        (sample, influence)
    };
    let kjac = layouts.iter().find(|l| l.0.icao == "KJAC").expect("KJAC's tiles");
    let largest = layouts.iter().max_by_key(|l| l.2).unwrap();
    let (base, big) = (mean(&kjac.0, &kjac.1), mean(&largest.0, &largest.1));
    println!(
        "gate 7: a surface sample at KJAC {:.0} ns, at {} {:.0} ns ({:.2}x); the pavement's share {:.0} ns and {:.0} ns",
        base.0 * 1e9,
        largest.0.icao,
        big.0 * 1e9,
        big.0 / base.0,
        base.1 * 1e9,
        big.1 * 1e9
    );
    assert!(big.0 <= 2.0 * base.0, "{} > 2 x {}", big.0, base.0);
}
