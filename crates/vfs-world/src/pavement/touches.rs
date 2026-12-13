//! Schema 2's rings may touch at a vertex, as simple features allow (review a7f5e590 on part 5
//! step 1); schema 1's checks are as they were.
use super::*;
use crate::airports::find_airport;

/// A closed ring through `points`.
fn ring(points: &[[f64; 2]]) -> Vec<Point> {
    let mut r = points.to_vec();
    r.push(points[0]);
    r
}
/// Antigravity's L: its inner corner, where holes touch it below, is (4096, 4096).
fn l() -> Vec<Point> {
    ring(&[
        [3000.0, 3000.0],
        [5200.0, 3000.0],
        [5200.0, 4096.0],
        [4096.0, 4096.0],
        [4096.0, 5200.0],
        [3000.0, 5200.0],
    ])
}

/// A hole touching its ring at one vertex is valid, whichever vertex it starts from: also from
/// the shared one, where the ring's crossing test lies on the boundary and here says outside.
#[test]
fn a_hole_may_touch_its_ring_at_one_vertex_whichever_it_starts_from() {
    let corners = [[4096.0, 4096.0], [3600.0, 4096.0], [3600.0, 3600.0], [4096.0, 3600.0]];
    assert!(!inside(corners[0], &l()));
    for k in 0..4 {
        for reversed in [false, true] {
            let mut c = corners.to_vec();
            c.rotate_left(k);
            if reversed {
                c.reverse();
            }
            assert!(polygon_valid_v2(&[l(), ring(&c)]), "{k} {reversed}");
        }
    }
}

/// Anything more than a touch at a shared vertex is refused: a crossing, a vertex on another
/// ring's edge, an edge along another's, and two shared vertices, which cut the interior in two.
#[test]
fn rings_may_not_cross_meet_inside_an_edge_overlap_or_touch_twice() {
    let refused = [
        ("crossing", ring(&[[3600.0, 3600.0], [4400.0, 3600.0], [4400.0, 4400.0], [3600.0, 4400.0]])),
        ("on an edge", ring(&[[3400.0, 3000.0], [3800.0, 3400.0], [3400.0, 3400.0]])),
        ("along an edge", ring(&[[3600.0, 3000.0], [4000.0, 3000.0], [4000.0, 3400.0], [3600.0, 3400.0]])),
        ("along the corner's edge", ring(&[[4096.0, 4096.0], [4600.0, 4096.0], [4600.0, 3600.0]])),
    ];
    for (case, hole) in refused {
        assert!(ring_valid(&hole), "{case}");
        assert!(!rings_touch_validly(&[l(), hole.clone()]), "{case}");
        assert!(!polygon_valid_v2(&[l(), hole]), "{case}");
    }
    // A hole from one corner of a square to the opposite one.
    let square = ring(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]);
    let twice = ring(&[[0.0, 0.0], [6.0, 4.0], [10.0, 10.0], [4.0, 6.0]]);
    assert!(!rings_touch_validly(&[square.clone(), twice]));
    // A hole whose two edges run along the square's edge, end to end: it shares both ends.
    let along = ring(&[[0.0, 0.0], [5.0, 0.0], [10.0, 0.0], [5.0, 5.0]]);
    assert!(ring_valid(&along));
    assert!(!rings_touch_validly(&[square.clone(), along]));
    let once = ring(&[[0.0, 0.0], [6.0, 4.0], [7.0, 7.0], [4.0, 6.0]]);
    assert!(polygon_valid_v2(&[square, once]));
}

/// Touches that close a loop of rings cut off the interior inside it, though no two rings touch
/// twice; touches that make no loop are valid.
#[test]
fn touches_may_not_close_a_loop_of_rings() {
    let outer = ring(&[[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]]);
    let h1 = ring(&[[10.0, 10.0], [20.0, 10.0], [15.0, 5.0]]);
    let h2 = ring(&[[20.0, 10.0], [15.0, 20.0], [25.0, 20.0]]);
    let h3 = ring(&[[15.0, 20.0], [10.0, 10.0], [5.0, 20.0]]);
    for pair in [[&h1, &h2], [&h2, &h3], [&h3, &h1]] {
        assert!(polygon_valid_v2(&[outer.clone(), pair[0].clone(), pair[1].clone()]));
    }
    assert!(!rings_touch_validly(&[outer.clone(), h1, h2, h3]));
    // The outer ring touching one hole at its corner, and that hole touching another: no loop.
    let a = ring(&[[0.0, 0.0], [10.0, 4.0], [4.0, 10.0]]);
    let b = ring(&[[10.0, 4.0], [20.0, 8.0], [14.0, 14.0]]);
    assert!(polygon_valid_v2(&[outer, a, b]));
}

/// A hole must still lie inside its ring: one touching it from outside is refused, though the
/// touch itself is valid.
#[test]
fn a_hole_touching_from_outside_is_refused() {
    let outside = ring(&[[4096.0, 4096.0], [4800.0, 4400.0], [4400.0, 4800.0]]);
    assert!(rings_touch_validly(&[l(), outside.clone()]));
    assert!(!polygon_valid_v2(&[l(), outside]));
}

/// Schema 1 still refuses a hole touching its ring at a vertex; the same hole moved off the
/// vertex is accepted, as before.
#[test]
fn a_bake_still_refuses_a_touching_hole() {
    let a = find_airport("KJAC").unwrap();
    let input = include_str!("../../data/pavement/KJAC/pavement.json");
    let with_hole = |shift: f64| {
        let mut data: serde_json::Value = serde_json::from_str(input).unwrap();
        let rings = data["features"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|f| f["source"]["id"] == 19637409)
            .unwrap()["geometry"]["rings"]
            .as_array_mut()
            .unwrap();
        assert_eq!(rings.len(), 1);
        let outer: Vec<[f64; 2]> = serde_json::from_value(rings[0].clone()).unwrap();
        // A small triangle in the corner at the ring's second vertex, `shift` of the way in.
        let (a, v, b) = (outer[0], outer[1], outer[2]);
        let at = |s: f64, t: f64| [0, 1].map(|i| v[i] + s * (a[i] - v[i]) + t * (b[i] - v[i]));
        let hole = vec![at(shift, shift), at(0.3, 0.1), at(0.1, 0.3), at(shift, shift)];
        rings.push(serde_json::json!(hole));
        serde_json::to_string(&data).unwrap()
    };
    assert!(Pavement::parse(input, &a).is_ok());
    assert!(Pavement::parse(&with_hole(0.05), &a).is_ok());
    assert!(Pavement::parse(&with_hole(0.0), &a).is_err());
}
