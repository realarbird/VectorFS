//! The generator's own tests: exact arithmetic, the tiler's cuts undone (gate 4's synthetic
//! cases, `docs/design/m8-pavement.md`), and the area. The KJAC gates are in `pavement/gates.rs`.
use super::*;
use crate::vector::{Aeroway, Polygon as TilePolygon, VectorFeature};

const B: i64 = 64;

fn q(n: i64, d: i64) -> Q {
    Q::new(i128::from(n), i128::from(d)).unwrap()
}
fn p(x: i64, y: i64) -> QPoint {
    [Q::int(x), Q::int(y)]
}

#[test]
fn rationals_are_exact_and_in_lowest_terms() {
    assert_eq!(q(6, -4), q(-3, 2));
    assert_eq!(q(1, 3).add(q(1, 6)).unwrap(), q(1, 2));
    assert_eq!(q(1, 3).sub(q(1, 2)).unwrap(), q(-1, 6));
    assert_eq!(q(2, 3).mul(q(9, 4)).unwrap(), q(3, 2));
    assert_eq!(q(2, 3).div(q(4, 9)).unwrap(), q(3, 2));
    assert!(q(1, 3) < q(1, 2) && q(-1, 2) < q(-1, 3));
    assert!(Q::int(8192).on_tile_line() && Q::int(-4096).on_tile_line());
    assert!(!Q::int(4095).on_tile_line() && !q(8193, 2).on_tile_line());
    assert!(Q::new(1, 0).is_err());
    // A crossing of a slanted edge with a tile line is a fraction, the same from either end.
    let (a, b) = (p(4040, 100), p(4150, 333));
    assert_eq!(crossing(a, b, 0, Q::int(4096)).unwrap(), [Q::int(4096), q(100 * 110 + 233 * 56, 110)]);
    assert_eq!(crossing(a, b, 0, Q::int(4096)).unwrap(), crossing(b, a, 0, Q::int(4096)).unwrap());
}

/// A polygon cut as the tiler cuts it: clipped to each tile's square widened by its buffer, the
/// cut's new vertices rounded to the grid, in tile-local units. `tiles` are the tiles' offsets.
fn tiler_polygon(rings: &[Vec<[i64; 2]>], tile: [i64; 2]) -> Option<TilePolygon> {
    let lo = [Q::int(tile[0] - B), Q::int(tile[1] - B)];
    let hi = [Q::int(tile[0] + EXTENT + B), Q::int(tile[1] + EXTENT + B)];
    let mut out: Vec<Vec<TilePoint>> = Vec::new();
    for ring in rings {
        let clipped = clip_ring(ring.iter().map(|v| p(v[0], v[1])).collect(), lo, hi).unwrap();
        let local: Vec<TilePoint> = clipped
            .iter()
            .map(|v| TilePoint {
                x: (v[0].to_f64().round() as i64 - tile[0]) as i32,
                y: (v[1].to_f64().round() as i64 - tile[1]) as i32,
            })
            .collect();
        if local.len() >= 3 {
            out.push(local);
        }
    }
    (!out.is_empty()).then(|| {
        let mut rings = out.into_iter();
        TilePolygon { exterior: rings.next().unwrap(), holes: rings.collect() }
    })
}
fn tiler_line(line: &[[i64; 2]], tile: [i64; 2]) -> Vec<Vec<TilePoint>> {
    let lo = [Q::int(tile[0] - B), Q::int(tile[1] - B)];
    let hi = [Q::int(tile[0] + EXTENT + B), Q::int(tile[1] + EXTENT + B)];
    let mut parts: Vec<Vec<TilePoint>> = Vec::new();
    let mut current: Vec<TilePoint> = Vec::new();
    let local = |v: QPoint| TilePoint {
        x: (v[0].to_f64().round() as i64 - tile[0]) as i32,
        y: (v[1].to_f64().round() as i64 - tile[1]) as i32,
    };
    for w in line.windows(2) {
        match clip_segment(p(w[0][0], w[0][1]), p(w[1][0], w[1][1]), lo, hi).unwrap() {
            Some((a, b)) => {
                if current.last() != Some(&local(a)) {
                    if current.len() >= 2 {
                        parts.push(std::mem::take(&mut current));
                    }
                    current = vec![local(a)];
                }
                current.push(local(b));
            }
            None => {
                if current.len() >= 2 {
                    parts.push(std::mem::take(&mut current));
                }
                current.clear();
            }
        }
    }
    if current.len() >= 2 {
        parts.push(current);
    }
    parts
}

fn tiles(n: [u32; 2]) -> Vec<TileKey> {
    (0..n[0])
        .flat_map(|x| (0..n[1]).map(move |y| TileKey::new(VECTOR_ZOOM, 100 + x, 200 + y).unwrap()))
        .collect()
}
fn offset(k: TileKey) -> [i64; 2] {
    [i64::from(k.x - 100) * EXTENT, i64::from(k.y - 200) * EXTENT]
}

/// The polygon cut into the tiles' pieces, put back together.
fn reunite(rings: &[Vec<[i64; 2]>], n: [u32; 2]) -> (Vec<QPolygon>, f64, usize, usize) {
    let geometries: Vec<(TileKey, TileGeometry)> = tiles(n)
        .into_iter()
        .filter_map(|k| {
            tiler_polygon(rings, offset(k)).map(|polygon| (k, TileGeometry::Polygons(vec![polygon])))
        })
        .collect();
    let pieces: Vec<Piece> = geometries
        .iter()
        .map(|(key, g)| Piece { key: *key, apron: true, reference: None, geometry: g })
        .collect();
    let count = pieces.len();
    let size = [i64::from(n[0]) * EXTENT, i64::from(n[1]) * EXTENT];
    let (polygons, seam, doubled) = union(&pieces, &offset, size).unwrap();
    (polygons, seam, doubled, count)
}
fn canonical(ring: &[[i64; 2]]) -> Vec<QPoint> {
    mend(ring.iter().map(|v| p(v[0], v[1])).collect())
}

/// Gate 4, synthetic: a square-ish apron with a slanted edge, cut into 2 and into 4 pieces, comes
/// back exactly; so does an L-shaped apron whose hole crosses a tile line.
#[test]
fn an_apron_cut_by_the_tiler_comes_back_exactly() {
    // Positive area, as the tiles have exteriors; the slanted edge crosses x = 4096 at whole
    // units, as do its cuts at the buffers.
    let square = vec![[3500, 3300], [3500, 4700], [4700, 4700], [4700, 3700], [4300, 3700], [3900, 3300]];
    let area = |r: &[[i64; 2]]| {
        (0..r.len())
            .map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1])
            .sum::<i64>()
    };
    let square: Vec<[i64; 2]> = if area(&square) > 0 { square } else { square.into_iter().rev().collect() };
    // Across one tile line only (2 pieces), then across both (4 pieces).
    let shifted: Vec<[i64; 2]> = square.iter().map(|v| [v[0], v[1] - 2800]).collect();
    for (rings, n, count) in [(vec![shifted], [2, 1], 2), (vec![square], [2, 2], 4)] {
        let (polygons, seam, doubled, pieces) = reunite(&rings, n);
        assert_eq!(pieces, count);
        assert_eq!((seam, doubled), (0.0, 0));
        assert_eq!(polygons, vec![vec![canonical(&rings[0])]]);
    }
    // The L, with a hole across x = 4096; the hole runs the other way.
    let l = vec![[3000, 3000], [3000, 5200], [3800, 5200], [3800, 3800], [5200, 3800], [5200, 3000]];
    let l: Vec<[i64; 2]> = if area(&l) > 0 { l } else { l.into_iter().rev().collect() };
    let hole = vec![[3900, 3200], [4300, 3200], [4300, 3600], [3900, 3600]];
    let hole: Vec<[i64; 2]> = if area(&hole) < 0 { hole } else { hole.into_iter().rev().collect() };
    let (polygons, seam, doubled, pieces) = reunite(&[l.clone(), hole.clone()], [2, 2]);
    // Three pieces: the L's notch holds the fourth tile (x, y > 4096), buffer and all.
    assert_eq!((pieces, seam, doubled), (3, 0.0, 0));
    assert_eq!(polygons, vec![vec![canonical(&l), canonical(&hole)]]);
}

fn oriented(ring: Vec<[i64; 2]>, positive: bool) -> Vec<[i64; 2]> {
    let area: i64 = (0..ring.len())
        .map(|i| ring[i][0] * ring[(i + 1) % ring.len()][1] - ring[(i + 1) % ring.len()][0] * ring[i][1])
        .sum();
    if (area > 0) == positive { ring } else { ring.into_iter().rev().collect() }
}

/// Antigravity's case (review 4c2fc561 on the note): an L whose inner corner lies on a corner of
/// four tiles, with a hole touching it there. The walk keeps them apart: the L, and its hole.
/// The L's two edges on the tile lines and the hole's two are real boundary, so they count in the
/// seam's length: 2 × 1104 + 2 × 496 units.
#[test]
fn a_hole_touching_its_ring_at_a_corner_of_four_tiles_stays_a_hole() {
    let l = oriented(
        vec![[3000, 3000], [5200, 3000], [5200, 4096], [4096, 4096], [4096, 5200], [3000, 5200]],
        true,
    );
    let hole = oriented(vec![[3600, 3600], [4096, 3600], [4096, 4096], [3600, 4096]], false);
    let (polygons, seam, doubled, pieces) = reunite(&[l.clone(), hole.clone()], [2, 2]);
    assert_eq!((pieces, seam, doubled), (4, 3200.0, 0));
    assert_eq!(polygons, vec![vec![canonical(&l), canonical(&hole)]]);
}

/// Two outer rings of one relation touching at a corner of four tiles stay two polygons.
#[test]
fn outer_rings_touching_at_a_corner_of_four_tiles_stay_apart() {
    let a = oriented(vec![[3000, 3000], [4096, 3000], [4096, 4096], [3000, 4096]], true);
    let b = oriented(vec![[4096, 4096], [5200, 4096], [5200, 5200], [4096, 5200]], true);
    let geometries: Vec<(TileKey, TileGeometry)> = tiles([2, 2])
        .into_iter()
        .map(|k| {
            let polygons: Vec<TilePolygon> =
                [&a, &b].iter().filter_map(|r| tiler_polygon(std::slice::from_ref(*r), offset(k))).collect();
            (k, TileGeometry::Polygons(polygons))
        })
        .collect();
    let pieces: Vec<Piece> = geometries
        .iter()
        .map(|(key, g)| Piece { key: *key, apron: true, reference: None, geometry: g })
        .collect();
    let (polygons, _, doubled) = union(&pieces, &offset, [2 * EXTENT, 2 * EXTENT]).unwrap();
    assert_eq!(doubled, 0);
    assert_eq!(polygons, vec![vec![canonical(&a)], vec![canonical(&b)]]);
}

/// Where the tiler's rounding leaves two pieces' crossings apart, the ring keeps the short
/// stretch of tile line between them, and says how long it is.
#[test]
fn pieces_that_disagree_on_a_tile_line_leave_a_short_edge_and_report_it() {
    // A slanted edge whose cuts at the buffers round: the two pieces cross x = 4096 apart.
    let ring = vec![[3000, 300], [3000, 1700], [5000, 1700], [5000, 1000], [3000 + 1500, 300 + 1]];
    let area = |r: &[[i64; 2]]| {
        (0..r.len())
            .map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1])
            .sum::<i64>()
    };
    let ring: Vec<[i64; 2]> = if area(&ring) > 0 { ring } else { ring.into_iter().rev().collect() };
    let (polygons, seam, doubled, pieces) = reunite(&[ring], [2, 1]);
    assert_eq!((pieces, doubled, polygons.len()), (2, 0, 1));
    assert!(seam > 0.0 && seam < 1.0, "{seam}");
}

/// Gate 4, synthetic: a line cut across 3 tiles comes back as the original polyline.
#[test]
fn a_line_cut_across_three_tiles_comes_back_exactly() {
    let line = [[3000, 1000], [5000, 3000], [9000, 3000]];
    let geometries: Vec<(TileKey, TileGeometry)> = tiles([3, 1])
        .into_iter()
        .map(|k| (k, TileGeometry::Lines(tiler_line(&line, offset(k)))))
        .filter(|(_, g)| matches!(g, TileGeometry::Lines(l) if !l.is_empty()))
        .collect();
    assert_eq!(geometries.len(), 3);
    let pieces: Vec<Piece> = geometries
        .iter()
        .map(|(key, g)| Piece { key: *key, apron: false, reference: None, geometry: g })
        .collect();
    let lines = join(&pieces, &offset).unwrap();
    assert_eq!(lines, vec![line.iter().map(|v| p(v[0], v[1])).collect::<Vec<_>>()]);
}

/// Where the rounding leaves a line's two pieces apart at the seam, they still join, within a
/// grid unit of the original.
#[test]
fn a_line_whose_cut_rounds_still_joins_within_a_unit() {
    let line = [[3000, 1000], [4500, 1100], [8500, 1500]];
    let geometries: Vec<(TileKey, TileGeometry)> =
        tiles([3, 1]).into_iter().map(|k| (k, TileGeometry::Lines(tiler_line(&line, offset(k))))).collect();
    let pieces: Vec<Piece> = geometries
        .iter()
        .map(|(key, g)| Piece { key: *key, apron: false, reference: None, geometry: g })
        .collect();
    let lines = join(&pieces, &offset).unwrap();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let original: Vec<[f64; 2]> = line.iter().map(|v| [v[0] as f64, v[1] as f64]).collect();
    for v in &lines[0] {
        let v = [v[0].to_f64(), v[1].to_f64()];
        let d = original
            .windows(2)
            .map(|w| crate::pavement::segment_distance(v, w[0], w[1]))
            .fold(f64::INFINITY, f64::min);
        assert!(d <= 1.0, "{v:?} lies {d} units off the line");
    }
    assert_eq!(lines[0].first().map(|v| [v[0].to_f64(), v[1].to_f64()]), Some([3000.0, 1000.0]));
    assert_eq!(lines[0].last().map(|v| [v[0].to_f64(), v[1].to_f64()]), Some([8500.0, 1500.0]));
}

#[test]
fn a_feature_wholly_in_one_tile_but_in_its_neighbour_s_buffer_is_not_doubled() {
    let ring = vec![[4000, 300], [4000, 900], [4090, 900], [4090, 300]];
    let area = |r: &[[i64; 2]]| {
        (0..r.len())
            .map(|i| r[i][0] * r[(i + 1) % r.len()][1] - r[(i + 1) % r.len()][0] * r[i][1])
            .sum::<i64>()
    };
    let ring: Vec<[i64; 2]> = if area(&ring) > 0 { ring } else { ring.into_iter().rev().collect() };
    let (polygons, seam, doubled, pieces) = reunite(std::slice::from_ref(&ring), [2, 1]);
    assert_eq!(pieces, 2, "the neighbour's buffer holds a copy");
    assert_eq!((seam, doubled), (0.0, 0));
    assert_eq!(polygons, vec![vec![canonical(&ring)]]);
}

/// KJAC's area is the 12 tiles the fixtures hold; an area larger than allowed is refused.
#[test]
fn the_area_covers_the_runways_and_the_margin() {
    let kjac = crate::airports::find_airport("KJAC").unwrap();
    let keys = area(&kjac).unwrap();
    assert_eq!(keys.len(), 12);
    assert_eq!((keys[0].x, keys[0].y, keys[11].x, keys[11].y), (3151, 5980, 3153, 5983));
    for icao in ["KBOS", "KJFK", "KLAX", "EGLL", "RJTT"] {
        let n = area(&crate::airports::find_airport(icao).unwrap()).unwrap().len();
        assert!((12..=MAX_AREA_TILES).contains(&n), "{icao}: {n}");
    }
}

fn feature(id: u64, class: &str, geometry: TileGeometry) -> VectorFeature<Aeroway> {
    VectorFeature {
        id: Some(id),
        ordinal: 0,
        extent: EXTENT as u32,
        geometry,
        attributes: Aeroway { class: Some(class.to_owned()), reference: None },
    }
}

/// The generator takes exactly the area's tiles, of one generation, at extent 4096; anything else
/// is refused rather than made into a partial layout.
#[test]
fn only_the_whole_area_of_one_generation_is_accepted() {
    let kjac = crate::airports::find_airport("KJAC").unwrap();
    let keys = area(&kjac).unwrap();
    let make = |key: TileKey, generation: &str| VectorTile {
        key,
        generation: generation.to_owned(),
        content_hash: format!("{:064x}", u64::from(key.x) * 10_000 + u64::from(key.y)),
        buildings: Vec::new(),
        water: Vec::new(),
        landuse: Vec::new(),
        landcover: Vec::new(),
        aeroways: Vec::new(),
        transportation: Vec::new(),
        piers: Vec::new(),
        dropped_features: 0,
        decoded_bytes: 0,
        reusable_until: None,
    };
    let all: Vec<VectorTile> = keys.iter().map(|&k| make(k, "g")).collect();
    let refs: Vec<&VectorTile> = all.iter().collect();
    let reason = |r: Result<GeneratedPavement>| match r {
        Err(WorldError::Pavement(reason)) => reason,
        other => panic!("{other:?}"),
    };
    assert_eq!(reason(generate(&kjac, &refs[1..])), "the tiles are not the airport's area");
    let twice: Vec<&VectorTile> = refs.iter().copied().chain(std::iter::once(refs[0])).collect();
    assert_eq!(reason(generate(&kjac, &twice)), "a tile was given twice");
    let other = make(keys[3], "h");
    let mixed: Vec<&VectorTile> =
        refs.iter().enumerate().map(|(i, &t)| if i == 3 { &other } else { t }).collect();
    assert_eq!(reason(generate(&kjac, &mixed)), "the tiles are not of one generation");
    assert_eq!(reason(generate(&kjac, &refs)), "the tiles hold no taxiway or apron for the airport");
    let mut odd = make(keys[0], "g");
    let mut f = feature(
        12,
        "taxiway",
        TileGeometry::Lines(vec![vec![TilePoint { x: 0, y: 0 }, TilePoint { x: 9, y: 9 }]]),
    );
    f.extent = 512;
    odd.aeroways.push(f);
    let with_odd: Vec<&VectorTile> =
        refs.iter().enumerate().map(|(i, &t)| if i == 0 { &odd } else { t }).collect();
    assert_eq!(reason(generate(&kjac, &with_odd)), "an aeroway layer's extent is not 4096");
}

fn empty_tile(key: TileKey) -> VectorTile {
    VectorTile {
        key,
        generation: "g".to_owned(),
        content_hash: format!("{:064x}", u64::from(key.x) * 10_000 + u64::from(key.y)),
        buildings: Vec::new(),
        water: Vec::new(),
        landuse: Vec::new(),
        landcover: Vec::new(),
        aeroways: Vec::new(),
        transportation: Vec::new(),
        piers: Vec::new(),
        dropped_features: 0,
        decoded_bytes: 0,
        reusable_until: None,
    }
}

/// A shape in KJAC's area grid, cut into its tiles as the tiler cuts it.
enum Cut {
    Polygon(Vec<Vec<[i64; 2]>>),
    Line(Vec<[i64; 2]>),
}

/// KJAC's area's tiles holding just `features`, each `(id, class, shape)`, and the area grid's
/// position of a point (radians), rounded.
fn kjac_with(features: &[(u64, &str, &Cut)]) -> Vec<VectorTile> {
    let kjac = crate::airports::find_airport("KJAC").unwrap();
    let keys = area(&kjac).unwrap();
    let (x0, y0) = (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.y).min().unwrap());
    keys.iter()
        .map(|&k| {
            let at = [i64::from(k.x - x0) * EXTENT, i64::from(k.y - y0) * EXTENT];
            let mut tile = empty_tile(k);
            for &(id, class, shape) in features {
                let geometry = match shape {
                    Cut::Polygon(rings) => tiler_polygon(rings, at).map(|p| TileGeometry::Polygons(vec![p])),
                    Cut::Line(line) => {
                        let parts = tiler_line(line, at);
                        (!parts.is_empty()).then_some(TileGeometry::Lines(parts))
                    }
                };
                if let Some(geometry) = geometry {
                    tile.aeroways.push(feature(id, class, geometry));
                }
            }
            tile
        })
        .collect()
}
fn kjac_grid(lat: f64, lon: f64) -> [i64; 2] {
    let keys = area(&crate::airports::find_airport("KJAC").unwrap()).unwrap();
    let (x0, y0) = (keys.iter().map(|k| k.x).min().unwrap(), keys.iter().map(|k| k.y).min().unwrap());
    [
        (mercator_u(lon) * WORLD).round() as i64 - i64::from(x0) * EXTENT,
        (mercator_v(lat) * WORLD).round() as i64 - i64::from(y0) * EXTENT,
    ]
}
fn ids(g: &GeneratedPavement) -> Vec<u64> {
    let data: serde_json::Value = serde_json::from_str(g.json()).unwrap();
    data["features"].as_array().unwrap().iter().map(|f| f["source"]["id"].as_u64().unwrap()).collect()
}
fn rectangle(lo: [i64; 2], hi: [i64; 2]) -> Vec<Vec<[i64; 2]>> {
    vec![oriented(vec![[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]], true)]
}

/// The home aerodrome is the aerodrome feature holding the most of the runway ends, at least
/// one, each of its pieces; with a tie, or no feature holding an end, the whole area is used
/// (review a7f5e590 on part 5 step 1).
#[test]
fn the_home_aerodrome_holds_the_most_runway_ends() {
    let kjac = crate::airports::find_airport("KJAC").unwrap();
    let r = &kjac.runways[0];
    let (e1, e2) = (kjac_grid(r.lat, r.lon), kjac_grid(r.end_lat, r.end_lon));
    let lo = [e1[0].min(e2[0]) - 100, e1[1].min(e2[1]) - 100];
    let hi = [e1[0].max(e2[0]) + 100, e1[1].max(e2[1]) + 100];
    // Around the runway, holding both ends, cut into several tiles' pieces.
    let both = Cut::Polygon(rectangle(lo, hi));
    // Around one end, and reaching east past the first.
    let one = Cut::Polygon(rectangle([e1[0] - 50, e1[1] - 50], [hi[0] + 700, e1[1] + 50]));
    // East of the runway, holding no end.
    let none = Cut::Polygon(rectangle([hi[0] + 100, e1[1] - 50], [hi[0] + 700, e1[1] + 50]));
    let mid = [(e1[0] + e2[0]) / 2, (e1[1] + e2[1]) / 2];
    let by_the_runway = Cut::Line(vec![mid, [mid[0] + 40, mid[1]]]);
    let east = Cut::Line(vec![[hi[0] + 300, e1[1]], [hi[0] + 400, e1[1]]]);
    let taxiways = [(12, "taxiway", &by_the_runway), (22, "taxiway", &east)];
    let run = |aerodromes: &[(u64, &Cut)]| {
        let mut features: Vec<(u64, &str, &Cut)> =
            aerodromes.iter().map(|&(id, cut)| (id, "aerodrome", cut)).collect();
        features.extend(taxiways);
        let tiles = kjac_with(&features);
        let g = generate(&kjac, &tiles.iter().collect::<Vec<_>>()).unwrap();
        (g.report().aerodrome, ids(&g))
    };
    assert!(kjac_with(&[(1000, "aerodrome", &both)]).iter().filter(|t| !t.aeroways.is_empty()).count() > 1);
    assert_eq!(run(&[(1000, &both), (2000, &one)]), (true, vec![1]));
    assert_eq!(run(&[(2000, &one)]), (true, vec![2]));
    assert_eq!(run(&[(1000, &both), (3000, &both), (2000, &one)]), (false, vec![1, 2]));
    assert_eq!(run(&[(3000, &none)]), (false, vec![1, 2]));
    assert_eq!(run(&[]), (false, vec![1, 2]));
}

/// A generated apron whose hole touches it at a corner validates (schema 2 allows the touch), the
/// hole starting at the shared corner as `mend` puts it; the hole pushed past the corner, so that
/// it crosses the apron, does not.
#[test]
fn a_generated_apron_with_a_hole_touching_its_corner_validates() {
    let kjac = crate::airports::find_airport("KJAC").unwrap();
    let keys = area(&kjac).unwrap();
    let x0 = keys.iter().map(|k| k.x).min().unwrap();
    let y0 = keys.iter().map(|k| k.y).min().unwrap();
    // Inside the tile at the area's second column and row, clear of its tile lines.
    let o = [EXTENT + 500, EXTENT + 500];
    let at = |x: i64, y: i64| [o[0] + x, o[1] + y];
    let l = oriented(
        vec![at(1096, 0), at(2200, 0), at(2200, 2200), at(0, 2200), at(0, 1096), at(1096, 1096)],
        true,
    );
    let hole = oriented(vec![at(1096, 1096), at(1600, 1096), at(1600, 1600), at(1096, 1600)], false);
    let apron = Cut::Polygon(vec![l, hole]);
    let tiles = kjac_with(&[(13, "apron", &apron)]);
    let g = generate(&kjac, &tiles.iter().collect::<Vec<_>>()).unwrap();
    assert_eq!(g.report().features, 1);
    let mut data: serde_json::Value = serde_json::from_str(g.json()).unwrap();
    let rings: Vec<Vec<[f64; 2]>> =
        serde_json::from_value(data["features"][0]["geometry"]["rings"].clone()).unwrap();
    assert_eq!(rings.len(), 2);
    assert!(rings[0].contains(&rings[1][0]), "the hole starts at the shared corner");
    let p = Pavement::parse(g.json(), &kjac).unwrap();
    let radians = |q: [i64; 2]| {
        let v = geodetic([Q::int(q[0]), Q::int(q[1])], x0, y0);
        (v[0] * DEG, v[1] * DEG)
    };
    for (q, paved) in [
        (at(1348, 1348), false),
        (at(1900, 1900), true),
        (at(1700, 300), true),
        (at(300, 1700), true),
        (at(500, 500), false),
    ] {
        let (lat, lon) = radians(q);
        assert_eq!(p.distance(lat, lon).is_some_and(|d| d <= 0.0), paved, "{q:?}");
    }
    // The shared corner moved a fifth of the hole's diagonal out, into the apron's notch.
    let (c, far) = (rings[1][0], rings[1][2]);
    let out = [0, 1].map(|i| c[i] + (c[i] - far[i]) * 0.2);
    let hole = data["features"][0]["geometry"]["rings"][1].as_array_mut().unwrap();
    let last = hole.len() - 1;
    hole[0] = serde_json::json!(out);
    hole[last] = serde_json::json!(out);
    assert!(Pavement::parse(&data.to_string(), &kjac).is_err());
}
