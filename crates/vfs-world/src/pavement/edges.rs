//! The nearest edge of a taxiway or an apron without measuring every one
//! (`docs/design/m8-nearest-edges.md`). Boxes round a few edges at a time decide which are
//! measured; what's measured is `segment_distance`, so every answer keeps its bits.
use super::{Bounds, Point, Shape, segment_distance};

/// Edges in one group.
const GROUP: usize = 8;
/// How much farther than the nearest edge so far a box must lie to be passed over, m. The
/// distances here round by some 1e-12 m, so no edge passed over could have come out nearer.
const SLACK: f64 = 1e-6;
/// How far `on` looks, m: anything over zero tells on the pavement from off it.
const NEAR: f64 = 1.0;

impl Bounds {
    /// Whether everything in the box is farther from `p` than `reach`, by more than `SLACK`.
    fn beyond(self, p: Point, reach: f64) -> bool {
        let out = |i: usize| (self.lo[i] - p[i]).max(p[i] - self.hi[i]).max(0.0);
        let (x, y, reach) = (out(0), out(1), reach + SLACK);
        x * x + y * y > reach * reach
    }
}

/// A line of points, or a closed ring, with a box round each group of its edges and round all.
#[derive(Debug)]
pub(super) struct Line {
    pub(super) points: Vec<Point>,
    groups: Vec<Bounds>,
    all: Bounds,
}
impl Line {
    pub(super) fn new(points: Vec<Point>) -> Self {
        let round = |points: &[Point]| Bounds::of(points.iter().copied(), 0.0);
        let mut line = Self { groups: Vec::new(), all: round(&points), points };
        line.groups = line.split().map(round).collect();
        line
    }
    /// The points of each group of edges, in order; a group's last point is the next one's first.
    fn split(&self) -> impl Iterator<Item = &[Point]> {
        let edges = self.points.len().saturating_sub(1);
        (0..edges).step_by(GROUP).map(move |from| &self.points[from..=(from + GROUP).min(edges)])
    }
    /// The distance to the nearest edge where that's less than `limit`, or else `limit`.
    fn nearest(&self, p: Point, limit: f64) -> f64 {
        let mut best = limit;
        if self.all.beyond(p, best) {
            return best;
        }
        for (group, points) in self.groups.iter().zip(self.split()) {
            if !group.beyond(p, best) {
                best = points.windows(2).map(|e| segment_distance(p, e[0], e[1])).fold(best, f64::min);
            }
        }
        best
    }
    /// `super::inside` for a ring: an odd number of edges pass to the point's right. A group that
    /// lies above, below or to the left of the point has none that do.
    fn holds(&self, p: Point) -> bool {
        let clear = |b: &Bounds| p[1] < b.lo[1] || p[1] > b.hi[1] || p[0] > b.hi[0] + SLACK;
        if clear(&self.all) {
            return false;
        }
        (self.groups.iter().zip(self.split()))
            .filter(|(group, _)| !clear(group))
            .fold(false, |yes, (_, points)| yes != super::inside(p, points))
    }
}

impl Shape {
    /// The signed distance to the shape's edge where that's over zero and under `limit`; zero or
    /// less anywhere on the shape, and `limit` or more anywhere else.
    pub(super) fn within(&self, p: Point, limit: f64) -> f64 {
        match self {
            // A meter past the limit, so that taking the radius off again can't round below it.
            Self::Corridor { line, radius, .. } => line.nearest(p, limit + radius + 1.0) - radius,
            Self::Polygon { rings, .. } => {
                if rings[0].holds(p) && !rings[1..].iter().any(|r| r.holds(p)) {
                    return 0.0;
                }
                rings.iter().fold(limit, |best, r| r.nearest(p, best))
            }
        }
    }
    /// Whether the point is on the shape: `distance` gives zero or less.
    pub(super) fn on(&self, p: Point) -> bool {
        self.bounds().contains(p) && self.within(p, NEAR) <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pavement::SHOULDER_REACH;

    /// A repeatable sequence of numbers in 0..1.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 11) as f64 / (1_u64 << 53) as f64
        }
    }

    fn corridor(points: Vec<Point>, radius: f64) -> Shape {
        let bounds = Bounds::of(points.iter().copied(), radius + SHOULDER_REACH);
        Shape::Corridor { line: Line::new(points), radius, bounds }
    }
    fn polygon(rings: Vec<Vec<Point>>) -> Shape {
        let bounds = Bounds::of(rings[0].iter().copied(), SHOULDER_REACH);
        Shape::Polygon { rings: rings.into_iter().map(Line::new).collect(), bounds }
    }
    /// A closed ring of `n` corners round `at`, its corners in and out by turns.
    fn star(at: Point, n: usize, radius: f64, turn: f64) -> Vec<Point> {
        let mut ring: Vec<Point> = (0..n)
            .map(|i| {
                let r = if i % 2 == 0 { radius } else { 0.6 * radius };
                let angle = turn * std::f64::consts::TAU * i as f64 / n as f64;
                [at[0] + r * angle.cos(), at[1] + r * angle.sin()]
            })
            .collect();
        ring.push(ring[0]);
        ring
    }
    fn lines(shape: &Shape) -> Vec<&Line> {
        match shape {
            Shape::Corridor { line, .. } => vec![line],
            Shape::Polygon { rings, .. } => rings.iter().collect(),
        }
    }

    /// NE1 (`docs/design/m8-nearest-edges.md`) on one shape at one point: `within` against the
    /// signed distance over every edge, at limits near and far, and `on`.
    fn same(shape: &Shape, p: Point) {
        let full = shape.signed_distance(p);
        for limit in [SHOULDER_REACH, 10.0, 1e-3, full.abs(), full.abs() + 1e-9, 1e4] {
            if limit <= 0.0 {
                continue;
            }
            let got = shape.within(p, limit);
            if full <= 0.0 {
                assert!(got <= 0.0, "{p:?}, limit {limit}: {got} for {full}");
            } else if full < limit {
                assert_eq!(got.to_bits(), full.to_bits(), "{p:?}, limit {limit}: {got} for {full}");
            } else {
                assert!(got >= limit, "{p:?}, limit {limit}: {got} for {full}");
            }
        }
        assert_eq!(shape.on(p), shape.distance(p).is_some_and(|d| d <= 0.0), "{p:?}: {full}");
    }

    /// NE1's made-up shapes: points at random, and exactly on corners, edges, the boxes' borders and
    /// in line with corners.
    #[test]
    fn ne1_the_nearest_edge_keeps_its_bits_on_made_up_shapes() {
        let mut dice = Dice(20_261_228);
        let mut shapes = Vec::new();
        for far in [0.0, 2.5e4] {
            for n in [2, 3, 8, 9, 10, 16, 17, 18, 24, 25, 41] {
                let mut points = vec![[far, -far]];
                while points.len() < n {
                    let last = points[points.len() - 1];
                    points.push([last[0] + 90.0 * dice.roll() - 25.0, last[1] + 90.0 * dice.roll() - 45.0]);
                }
                if n > 4 {
                    points[n / 2] = points[n / 2 - 1]; // An edge of no length.
                }
                shapes.push(corridor(points.clone(), 7.5));
                shapes.push(corridor(points, 0.25));
            }
            for n in [4, 6, 8, 16, 24, 40] {
                for turn in [1.0, -1.0] {
                    let at = [far + 3.0, 7.0 - far];
                    let outer = star(at, n, 200.0, turn);
                    shapes.push(polygon(vec![outer.clone()]));
                    let hole = star([at[0] - 20.0, at[1]], 10, 30.0, -turn);
                    // A hole that touches the outer ring at one of its corners.
                    let corner = outer[0];
                    let touching = vec![
                        corner,
                        [corner[0] - 40.0, corner[1] + 4.0],
                        [corner[0] - 40.0, corner[1] - 4.0],
                        corner,
                    ];
                    shapes.push(polygon(vec![outer, hole, touching]));
                }
            }
            let square =
                |a: f64, b: f64| vec![[far + a, a], [far + b, a], [far + b, b], [far + a, b], [far + a, a]];
            shapes.push(polygon(vec![square(0.0, 100.0), square(40.0, 60.0)]));
        }
        let mut n = 0;
        for shape in &shapes {
            let mut points = Vec::new();
            let mut marks: Vec<Point> = Vec::new();
            for line in lines(shape) {
                marks.extend(&line.points);
                marks.extend(line.groups.iter().flat_map(|b| [b.lo, b.hi]));
                for e in line.points.windows(2) {
                    points.push([0.5 * (e[0][0] + e[1][0]), 0.5 * (e[0][1] + e[1][1])]);
                }
            }
            for &mark in &marks {
                let other = marks[(dice.roll() * marks.len() as f64) as usize];
                points.extend([mark, [mark[0], other[1]], [other[0], mark[1]]]);
                for by in [1e-9, 1e-6, 2e-6, 0.3, 9.99, 79.999_999_9, 80.0] {
                    points.extend([[mark[0] + by, mark[1]], [mark[0], mark[1] - by]]);
                    points.push([mark[0] - 0.6 * by, mark[1] + 0.8 * by]);
                }
            }
            let b = shape.bounds();
            for _ in 0..4000 {
                points.push([0, 1].map(|i| b.lo[i] + dice.roll() * (b.hi[i] - b.lo[i])));
            }
            points.iter().for_each(|&p| same(shape, p));
            n += points.len();
        }
        println!("NE1: {} shapes, {n} points", shapes.len());
    }

    /// NE1 on shapes made at random: edges of a hair's length beside edges of kilometers, corners and
    /// points a few steps of the last digit from level with each other, rings that cross themselves, far
    /// from the origin too. Two guards show only here: `SLACK` in the count and the meter past a limit.
    #[test]
    fn ne1_the_nearest_edge_keeps_its_bits_on_random_shapes() {
        let mut dice = Dice(2);
        // Not a few steps from zero itself: places made from latitudes are equal or some 1e-10 m apart,
        // and nearer than some 1e-317 m the plain count rounds too.
        let step = |v: f64, n: usize| {
            let n = n as i64 - 4;
            if v.abs() < 1e-3 {
                v + n as f64 * 1e-13
            } else {
                f64::from_bits((v.to_bits() as i64 + n) as u64)
            }
        };
        for round in 0..1000 {
            let mut one_of = |n: usize| (dice.roll() * n as f64) as usize;
            let (far, n) = ([0.0, 1e3, 5e4, 2e5][one_of(4)], 2 + one_of(60));
            let mut points = vec![[far * (dice.roll() - 0.5), far * (dice.roll() - 0.5)]];
            while points.len() < n {
                let last = points[points.len() - 1];
                let size = [1e-9, 1e-4, 0.5, 20.0, 300.0, 6000.0][(dice.roll() * 6.0) as usize];
                let next = last.map(|v| v + size * (dice.roll() - 0.5));
                points.push(match (dice.roll() * 8.0) as usize {
                    0 => [next[0], last[1]],
                    1 => [next[0], step(last[1], (dice.roll() * 9.0) as usize)],
                    2 => [last[0], next[1]],
                    3 => last,
                    4 => points[(dice.roll() * points.len() as f64) as usize],
                    _ => next,
                });
            }
            let shape = if round % 2 == 0 {
                corridor(points, [0.01, 3.0, 7.5, 40.0][(dice.roll() * 4.0) as usize])
            } else {
                let closed = |part: &[Point]| part.iter().chain(&part[..1]).copied().collect();
                polygon(points.chunks((n / 3).max(4)).map(closed).collect())
            };
            let marks: Vec<Point> = (lines(&shape).iter())
                .flat_map(|line| {
                    line.points.iter().copied().chain(line.groups.iter().flat_map(|b| [b.lo, b.hi]))
                })
                .collect();
            for _ in 0..400 {
                let [a, b] = [0; 2].map(|_| marks[(dice.roll() * marks.len() as f64) as usize]);
                let mut p = match (dice.roll() * 4.0) as usize {
                    0 => [a[0], b[1]],
                    1 => a,
                    2 => {
                        let t = dice.roll();
                        [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
                    }
                    _ => [a[0], b[1]].map(|v| step(v, (dice.roll() * 9.0) as usize)),
                };
                if dice.roll() < 0.6 {
                    let by = [1e-9, 1e-6, 1.0, 10.0, 80.0, 90.0, 400.0][(dice.roll() * 7.0) as usize];
                    let angle = dice.roll() * std::f64::consts::TAU;
                    p = [p[0] + by * angle.cos(), p[1] + by * angle.sin()];
                }
                same(&shape, p);
                for line in lines(&shape) {
                    assert_eq!(line.holds(p), super::super::inside(p, &line.points), "{p:?}");
                }
            }
        }
    }

    /// The groups cover every edge once, in order, each within its box.
    #[test]
    fn every_edge_is_in_one_group() {
        for n in 2..45 {
            let points: Vec<Point> = (0..n).map(|i| [f64::from(i), f64::from(i * i % 7)]).collect();
            let line = Line::new(points.clone());
            let edges: Vec<&[Point]> = line.split().flat_map(|g| g.windows(2)).collect();
            assert_eq!(edges, points.windows(2).collect::<Vec<_>>());
            assert_eq!(line.groups.len(), line.split().count());
            for (group, points) in line.groups.iter().zip(line.split()) {
                assert!(points.len() <= GROUP + 1 && points.iter().all(|&p| group.contains(p)));
            }
        }
    }
}
