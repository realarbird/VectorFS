//! ArcticDEM's ground in the elevation tiles, put at its height over the sea
//! (docs/design/m8-arctic-terrain.md).
//!
//! The tiles are a mosaic of surveys. ArcticDEM gives heights over the ellipsoid and the others over
//! the sea, and the mosaic mixed them as they were, so its ground is off by the geoid's height. Each
//! tile's reply names its sources. In a tile of ArcticDEM's alone the geoid's height comes off
//! everywhere; in one it shares, first comes working out which posts are its own.
//!
//! That is by the steps where two surveys meet. Taking the geoid's height off some of the posts
//! takes those steps away or makes new ones, and the choice of posts that leaves the least is found
//! exactly ([`cut`]). How near each choice comes to the zoom 9 tile, which holds no ArcticDEM,
//! decides where there are no steps. A tile's answer is then settled with its four neighbors', so
//! the ground doesn't step where two tiles meet.
//!
//! Heights here are whole 256ths of a metre, as the tiles store them, so every machine gets the
//! same bits.

mod cut;

use crate::error::WorldError;
use crate::geoid::Geoid;
use crate::tiles::{TILE_SIZE, TerrainTile, TileKey, inverse_mercator_v, mercator_v};
use cut::{Edge, cut, join};
use std::f64::consts::PI;
use std::sync::Arc;
use vfs_core::fdlibm::oracle as math;

const N: usize = TILE_SIZE;
const POSTS: usize = N * N;
/// A metre, in the units the heights are held in.
const METRE: i32 = 256;
/// Zoom 9 and coarser hold none.
const FIRST_ZOOM: u8 = 10;
/// The zoom whose tiles the others are compared with.
pub(crate) const PLAIN_ZOOM: u8 = 9;
/// Under this height of the geoid's there's no telling a step from the ground's own, so the tile is
/// all one survey's or all another's.
const FAINT: i32 = 5 * METRE;
/// How far ArcticDEM's ground and the other surveys' are from zoom 9's, metres: the middle tile's
/// distance, over 450 tiles of one survey each.
const SPREAD: [f64; 2] = [6.0, 1.0];
/// What a post's leaning counts for against a step, metres. It's little, as zoom 9's error is much
/// the same over a whole tile: its posts aren't 65,536 opinions. The gates on real tiles pass with
/// anything from 0.0007 to 0.04.
const LEANING: f64 = 0.016;
/// The largest a neighbor's regions are, posts across: 34 of the 6,144 edge posts of gate 4's mixed
/// pairs are by a seam with 16 or 8, and 37 with 32, 64 or no limit.
const PIECE: usize = 16;
/// A leaning nothing outweighs.
const CERTAIN: i64 = 1 << 50;
/// As much for one post, so that a tile's sum doesn't overflow.
const SURE_POST: i64 = 1 << 30;

/// Whether a tile can hold any of ArcticDEM: it's fine enough, and reaches north of 59°, or of 50°
/// between 150° E and 130° W.
pub(crate) fn possible(key: TileKey) -> bool {
    if key.z < FIRST_ZOOM {
        return false;
    }
    let n = f64::from(1_u32 << key.z);
    let north_of = |degrees: f64| f64::from(key.y) / n < mercator_v(degrees.to_radians());
    let (west, east) = (f64::from(key.x) / n * 360.0 - 180.0, f64::from(key.x + 1) / n * 360.0 - 180.0);
    north_of(59.0) || (north_of(50.0) && (east > 150.0 || west < -130.0))
}

/// What a tile's reply says it was made from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sources {
    /// The 50 km squares of ArcticDEM named, by their west and south edges on its polar grid, metres.
    squares: Vec<[i32; 2]>,
    /// Another survey's, or the sea bed's.
    others: bool,
    /// Another's than the sea bed's.
    surveys: bool,
}

impl Sources {
    /// The names as the header has them: `pgdc_5m/14_51_2_2_5m_v2.0.tif, gmted/50N120E_….tif`.
    pub fn parse(header: &str) -> Result<Self, WorldError> {
        let unread = WorldError::Tile("what it was made from can't be read");
        let mut sources = Self { squares: Vec::new(), others: false, surveys: false };
        for name in header.split(',').map(str::trim) {
            let Some((survey, file)) = name.split_once('/').filter(|(a, b)| !a.is_empty() && !b.is_empty())
            else {
                return Err(unread);
            };
            if survey != "pgdc_5m" {
                sources.others = true;
                sources.surveys |= survey != "etopo1";
                continue;
            }
            let Some(square) = square(file) else { return Err(unread) };
            if !sources.squares.contains(&square) {
                sources.squares.push(square);
            }
        }
        Ok(sources)
    }

    fn any(&self) -> bool {
        !self.squares.is_empty()
    }

    /// Whether the tile's posts have to be told apart.
    pub fn shared(&self) -> bool {
        self.any() && self.others
    }
}

/// `14_51_2_2_5m_v2.0.tif`: row 14 and column 51 of 100 km squares counted from 4,000 km below and
/// left of the pole, then the column and row of its quarter. Some are in a folder of the first two.
fn square(file: &str) -> Option<[i32; 2]> {
    let mut parts = file.rsplit('/').next()?.split('_');
    let mut next = || parts.next()?.parse::<i32>().ok();
    let (row, column, right, up) = (next()?, next()?, next()?, next()?);
    let known = (1..=80).contains(&row) && (1..=80).contains(&column);
    let quarter = (1..=2).contains(&right) && (1..=2).contains(&up);
    (known && quarter && parts.next() == Some("5m")).then_some([
        -4_000_000 + (column - 1) * 100_000 + (right - 1) * 50_000,
        -4_000_000 + (row - 1) * 100_000 + (up - 1) * 50_000,
    ])
}

/// Which of a tile's posts lie in any of the squares named, on the grid ArcticDEM is on, EPSG:3413:
/// polar stereographic on WGS 84, true at 70° N, 45° W downward.
fn within(key: TileKey, squares: &[[i32; 2]]) -> Vec<bool> {
    const A: f64 = 6_378_137.0;
    const FLAT: f64 = 1.0 / 298.257_223_563;
    let e = (2.0 * FLAT - FLAT * FLAT).sqrt();
    // The distance from the pole goes as exp(-q), q being the latitude as an ellipsoid's Mercator
    // map has it: the sphere's, asinh(tan(latitude)), less e atanh(e sin(latitude)).
    let from_pole = |sphere: f64| {
        let sinh = math::sinh(sphere);
        let cosh = (1.0 + sinh * sinh).sqrt();
        let x = e * sinh / cosh;
        let q = sphere - e * x * (1.0 + x * x * (1.0 / 3.0 + x * x * (1.0 / 5.0 + x * x / 7.0)));
        let sinh = math::sinh(q);
        1.0 / ((1.0 + sinh * sinh).sqrt() + sinh)
    };
    let true_at = 70.0_f64.to_radians();
    let sin = math::sin(true_at);
    let scale = A * math::cos(true_at)
        / (1.0 - e * e * sin * sin).sqrt()
        / from_pole(math::asinh(math::tan(true_at)));
    let n = f64::from(1_u32 << key.z);
    let along = |tile: u32, post: usize| (f64::from(tile) + (post as f64 + 0.5) / N as f64) / n;
    let columns: Vec<[f64; 2]> = (0..N)
        .map(|q| {
            let turn = 2.0 * PI * along(key.x, q) - PI + PI / 4.0;
            [math::sin(turn), -math::cos(turn)]
        })
        .collect();
    let mut inside = vec![false; POSTS];
    for (r, row) in inside.as_chunks_mut::<N>().0.iter_mut().enumerate() {
        let distance = scale * from_pole(PI * (1.0 - 2.0 * along(key.y, r)));
        for (post, [x, y]) in row.iter_mut().zip(&columns) {
            let at = [distance * x, distance * y];
            *post =
                squares.iter().any(|s| (0..2).all(|k| (0.0..50_000.0).contains(&(at[k] - f64::from(s[k])))));
        }
    }
    inside
}

/// The geoid's height at each of a tile's posts, metres. It's read at a few and drawn straight
/// between them: it bends by less than a millimetre from one to the next.
fn undulation(key: TileKey, geoid: &Geoid) -> Vec<f64> {
    const STEPS: usize = 16;
    const EACH: usize = N / STEPS;
    let n = f64::from(1_u32 << key.z);
    let mut coarse = [[0.0; STEPS + 1]; STEPS + 1];
    for (j, row) in coarse.iter_mut().enumerate() {
        let lat = inverse_mercator_v((f64::from(key.y) + j as f64 / STEPS as f64) / n);
        for (i, at) in row.iter_mut().enumerate() {
            *at = geoid.sample(lat, 2.0 * PI * (f64::from(key.x) + i as f64 / STEPS as f64) / n - PI);
        }
    }
    let between: [f64; EACH] = std::array::from_fn(|k| (k as f64 + 0.5) / EACH as f64);
    let mut out = Vec::with_capacity(POSTS);
    for rows in coarse.windows(2) {
        for t in between {
            let row: [f64; STEPS + 1] = std::array::from_fn(|i| rows[0][i] * (1.0 - t) + rows[1][i] * t);
            for ends in row.windows(2) {
                out.extend(between.map(|t| ends[0] * (1.0 - t) + ends[1] * t));
            }
        }
    }
    out
}

/// The zoom 9 tile's height at each post of a finer tile under it.
fn plain(key: TileKey, over: &TerrainTile) -> Vec<i32> {
    let across = f64::from(1_u32 << (key.z - PLAIN_ZOOM));
    let split = |tile: u32, post: usize| {
        let at = (f64::from(tile) + (post as f64 + 0.5) / N as f64) / across;
        let at = (at - at.floor()) * N as f64 - 0.5;
        let near = at.floor().clamp(0.0, (N - 2) as f64);
        (near as usize, (at - near).clamp(0.0, 1.0))
    };
    let columns: Vec<_> = (0..N).map(|q| split(key.x, q)).collect();
    let height = |r: usize, q: usize| f64::from(over.heights()[r * N + q]);
    let mut out = Vec::with_capacity(POSTS);
    for r in 0..N {
        let (j, t) = split(key.y, r);
        out.extend(columns.iter().map(|&(i, s)| {
            let row = |j: usize| height(j, i) * (1.0 - s) + height(j, i + 1) * s;
            units(row(j) * (1.0 - t) + row(j + 1) * t)
        }));
    }
    out
}

/// To the nearest 256th of a metre. Rounding up from under any height there is keeps this to sums
/// and a cast, which a tile's worth of posts wants.
fn units(metres: f64) -> i32 {
    const UNDER: i32 = 65_536 * METRE;
    (metres * f64::from(METRE) + f64::from(UNDER) + 0.5) as i32 - UNDER
}

/// The natural logarithm, from sums and products alone: std's isn't the same on every platform.
fn ln(x: f64) -> f64 {
    let bits = x.to_bits();
    let twos = (bits >> 52) as i32 - 1023;
    let rest = f64::from_bits(bits & ((1 << 52) - 1) | 1023 << 52);
    let t = (rest - 1.0) / (rest + 1.0);
    let square = t * t;
    let series = (0..12).rev().fold(0.0, |sum, k| sum * square + 1.0 / f64::from(2 * k + 1));
    f64::from(twos) * std::f64::consts::LN_2 + 2.0 * t * series
}

/// How much likelier it is that a post `off` from zoom 9 is ArcticDEM's than another survey's.
/// Both have a few posts very far off, so a far one counts for little more than a near one.
fn likelier(off: i32, geoid: i32) -> i64 {
    let square = |a: i32| {
        let metres = f64::from(a) / f64::from(METRE);
        metres * metres
    };
    let [its, others] = SPREAD;
    let ratio = (others + square(off) / others) / (its + square(off - geoid) / its);
    (ln(ratio) * LEANING * f64::from(METRE)) as i64
}

/// How much more it costs, at a step of `step` onto a post further on, that only the further post
/// is ArcticDEM's, and that only the nearer is.
fn change(step: i32, geoid: i32) -> (i64, i64) {
    (i64::from((step - geoid).abs() - step.abs()), i64::from((step + geoid).abs() - step.abs()))
}

/// The gentler of the ground's slopes either side of a step, as its own slope there: none where they
/// don't agree on which way is up.
fn gentler(a: i32, b: i32) -> i32 {
    a.min(b).max(0) + a.max(b).min(0)
}

/// How far the ground steps from each post to the one `stride` further on, over its own slope
/// there. 0 for the last of a line, which has none.
fn steps(heights: &[i32], stride: usize) -> Vec<i32> {
    let mut rise = vec![0; POSTS];
    for (rise, (near, far)) in rise.iter_mut().zip(heights.iter().zip(&heights[stride..])) {
        *rise = far - near;
    }
    let mut out = vec![0; POSTS];
    let inner = stride..POSTS - stride;
    let beside = rise.iter().zip(&rise[2 * stride..]);
    for ((out, rise), (before, after)) in out[inner.clone()].iter_mut().zip(&rise[inner]).zip(beside) {
        *out = rise - gentler(*before, *after);
    }
    // The first, the last and the one that isn't a step.
    for line in 0..N {
        let at = |k: usize| if stride == 1 { line * N + k } else { k * N + line };
        out[at(0)] = rise[at(0)] - rise[at(1)];
        out[at(N - 2)] = rise[at(N - 2)] - rise[at(N - 3)];
        out[at(N - 1)] = 0;
    }
    out
}

fn median(values: &mut [i32]) -> i32 {
    let middle = values.len() / 2;
    *values.select_nth_unstable(middle).1
}

/// The posts of rough ground: those with no calm square of 5 by 5 round them, where at most five of
/// the 25 bend by over 3 cm from one post to the next. None of 133 tiles of the sea bed's alone has
/// one.
fn rough(heights: &[i32]) -> Vec<bool> {
    const BEND: i32 = 8;
    const BENT: u8 = 5;
    const SIZE: usize = 5;
    let inner = |k: usize| k.clamp(1, N - 2);
    let mut bent = Vec::with_capacity(POSTS);
    for r in 0..N {
        bent.extend((0..N).map(|q| {
            let bend = |i: usize, stride: usize| heights[i + stride] - 2 * heights[i] + heights[i - stride];
            let most = bend(r * N + inner(q), 1).abs().max(bend(inner(r) * N + q, N).abs());
            u8::from(most > BEND)
        }));
    }
    // How many are bent in the square whose first post each is, then whether one it's in is calm.
    let mut squares = bent;
    for stride in [1, N] {
        let one = squares.clone();
        for k in 1..SIZE {
            squares.iter_mut().zip(&one[k * stride..]).for_each(|(sum, bent)| *sum += bent);
        }
    }
    let whole = |i: usize| i / N <= N - SIZE && i % N <= N - SIZE;
    let mut calm: Vec<bool> = squares.iter().enumerate().map(|(i, bent)| *bent <= BENT && whole(i)).collect();
    for stride in [1, N] {
        let first = calm.clone();
        for k in 1..SIZE {
            calm[k * stride..].iter_mut().zip(&first).for_each(|(calm, first)| *calm |= first);
        }
    }
    calm.iter().map(|calm| !calm).collect()
}

/// A tile that may be ArcticDEM's in part, as the choice sees it. Its nodes are the posts beside a
/// step worth a look, one each, and the ground between them, one to a square, as large as will go.
struct Shared {
    heights: Vec<i32>,
    geoid: Vec<i32>,
    /// Each post's node; `OUTSIDE` for one that can't be ArcticDEM's.
    node: Vec<u32>,
    /// Each node's first post, and how many it is across.
    squares: Vec<(usize, usize)>,
    /// Each node's leaning, with what the steps from it onto posts outside cost.
    lean: Vec<i64>,
    links: Vec<Link>,
}

/// The ground between two nodes that touch.
struct Link {
    edge: Edge,
    /// Whether it steps.
    parted: bool,
}

const OUTSIDE: u32 = u32::MAX;
/// The largest square one node has.
const LARGEST: usize = 8;

/// Whether a step is worth a look, where the geoid is `mid` high.
fn worth_a_look(step: i32, mid: i32) -> bool {
    step.abs() * 4 > mid.abs()
}

impl Shared {
    fn new(
        key: TileKey,
        heights: Vec<i32>,
        geoid: Vec<i32>,
        Sources { squares, surveys, .. }: &Sources,
        over: &TerrainTile,
    ) -> Self {
        let inside = within(key, squares);
        let off: Vec<i32> = heights.iter().zip(plain(key, over)).map(|(h, p)| h - p).collect();
        let mid = geoid[POSTS / 2 + N / 2];
        if mid.abs() < FAINT {
            return Self::whole(heights, geoid, &inside, &off, mid);
        }
        let (east, south) = (steps(&heights, 1), steps(&heights, N));
        // The posts that can't share a node.
        let mut apart: Vec<bool> = inside.iter().map(|inside| !inside).collect();
        for (steps, stride) in [(&east, 1), (&south, N)] {
            let near: Vec<bool> = steps.iter().map(|&step| worth_a_look(step, mid)).collect();
            apart.iter_mut().zip(&near).for_each(|(apart, near)| *apart |= near);
            apart[stride..].iter_mut().zip(&near).for_each(|(apart, near)| *apart |= near);
        }
        // The sea bed's own ground is never rough, so beside it alone, what is has to be ArcticDEM's.
        let sure = (!surveys).then(|| rough(&heights));
        let sure = |i: usize| sure.as_ref().is_some_and(|sure| sure[i]);
        let mut shared = Self {
            heights,
            geoid,
            node: vec![OUTSIDE; POSTS],
            squares: Vec::with_capacity(POSTS / 8),
            lean: Vec::with_capacity(POSTS / 8),
            links: Vec::with_capacity(POSTS / 4),
        };
        let mut offs = Vec::with_capacity(LARGEST * LARGEST);
        let mut left = Vec::new();
        for i in (0..POSTS).step_by(LARGEST).filter(|i| (i / N).is_multiple_of(LARGEST)) {
            left.push((i, LARGEST));
            while let Some((first, size)) = left.pop() {
                let rows = || (0..size).map(|r| first + r * N..first + r * N + size);
                let mixed = || rows().flatten().any(|i| sure(i) != sure(first));
                if size > 1 && (rows().any(|row| apart[row].contains(&true)) || !surveys && mixed()) {
                    let half = size / 2;
                    left.extend([0, half, half * N, half * N + half].map(|more| (first + more, half)));
                    continue;
                }
                if !inside[first] {
                    continue;
                }
                offs.clear();
                for row in rows() {
                    shared.node[row.clone()].fill(shared.squares.len() as u32);
                    offs.extend_from_slice(&off[row]);
                }
                let each = if sure(first) { SURE_POST } else { likelier(median(&mut offs), mid) };
                shared.lean.push(each * (size * size) as i64);
                shared.squares.push((first, size));
            }
        }
        shared.link(&east, &south, mid);
        shared
    }

    /// Links each node with those east and south of it, and counts its steps onto posts outside.
    fn link(&mut self, east: &[i32], south: &[i32], mid: i32) {
        for (a, &(first, size)) in self.squares.iter().enumerate() {
            for (steps, on, along) in [(east, 1, N), (south, N, 1)] {
                let line = if on == 1 { first % N } else { first / N };
                let costs = |i: usize| change(steps[i], (self.geoid[i] + self.geoid[i + on]) / 2);
                if line + size < N {
                    for i in (0..size).map(|k| first + (size - 1) * on + k * along) {
                        let (far, nearer) = costs(i);
                        let edge = (a as u32, self.node[i + on], nearer, far);
                        match self.links.last_mut() {
                            _ if edge.1 == OUTSIDE => self.lean[a] -= nearer,
                            Some(Link { edge: last, .. }) if (last.0, last.1) == (edge.0, edge.1) => {
                                last.2 += nearer;
                                last.3 += far;
                            }
                            _ => self.links.push(Link { edge, parted: worth_a_look(steps[i], mid) }),
                        }
                    }
                }
                if line > 0 {
                    for i in (0..size).map(|k| first - on + k * along) {
                        if self.node[i] == OUTSIDE {
                            self.lean[a] -= costs(i).0;
                        }
                    }
                }
            }
        }
    }

    /// Where the geoid's height is too faint to find steps by: the squares are ArcticDEM's unless
    /// the middle post is within 3 m of zoom 9, or half the geoid's height where that's less.
    fn whole(heights: Vec<i32>, geoid: Vec<i32>, inside: &[bool], off: &[i32], mid: i32) -> Self {
        let mut offs: Vec<i32> =
            off.iter().zip(inside).filter(|(_, inside)| **inside).map(|(&off, _)| off).collect();
        let over =
            if offs.is_empty() { -1 } else { median(&mut offs).abs() - (3 * METRE).min(mid.abs() / 2) };
        let sure = (f64::from(over.abs().min(2 * METRE)) * LEANING).max(1.0) as i64;
        let post = if over >= 0 { sure } else { -sure };
        let nodes = usize::from(!offs.is_empty());
        let node = inside.iter().map(|&inside| if inside { 0 } else { OUTSIDE }).collect();
        let lean = vec![post * offs.len() as i64; nodes];
        Self { heights, geoid, node, squares: vec![(0, N); nodes], lean, links: Vec::new() }
    }

    /// The nodes' links and leanings as [`cut`] takes them.
    fn graph(&self) -> (Vec<Edge>, Vec<i64>) {
        let (mut edges, mut lean) = (Vec::with_capacity(self.links.len() + N), self.lean.clone());
        for link in &self.links {
            join(&mut edges, &mut lean, link.edge);
        }
        (edges, lean)
    }

    /// The posts that are ArcticDEM's, the choice made for the tile and its four neighbors' regions
    /// together: east, west, south and north, `None` for one that can't matter.
    fn settle(&self, beside: &[Option<Arc<Answer>>; 4]) -> Vec<bool> {
        let (mut edges, mut lean) = self.graph();
        for (side, theirs) in beside.iter().enumerate() {
            let Some(theirs) = theirs else { continue };
            let first = lean.len() as u32;
            lean.extend(&theirs.lean);
            for &(a, b, nearer, far) in &theirs.edges {
                join(&mut edges, &mut lean, (a + first, b + first, nearer, far));
            }
            let mine = Side::new(side, &self.heights, &self.geoid);
            let (edge, regions) = &theirs.sides[side ^ 1];
            for (k, i) in Side::along(side).enumerate() {
                let ground = gentler(mine.heights[k] - mine.behind[k], edge.behind[k] - edge.heights[k]);
                let step = edge.heights[k] - mine.heights[k] - ground;
                let (far, nearer) = change(step, (mine.geoid[k] + edge.geoid[k]) / 2);
                let b = first + regions[k];
                match self.node[i] {
                    OUTSIDE => lean[b as usize] -= far,
                    a => join(&mut edges, &mut lean, (a, b, nearer, far)),
                }
            }
        }
        let its = cut(&edges, lean);
        self.node.iter().map(|&n| n != OUTSIDE && its[n as usize]).collect()
    }

    /// The tile's own answer, with nothing asked of its neighbors, as they see it. A region ends at
    /// a step too, and at every [`PIECE`] posts, so a neighbor that knows better can turn part of it.
    fn answer(&self) -> Answer {
        let (edges, lean) = self.graph();
        let its = cut(&edges, lean);
        // Nodes of one region lead to the same one of them.
        let mut leads: Vec<u32> = (0..self.squares.len() as u32).collect();
        fn end(leads: &mut [u32], mut a: u32) -> u32 {
            while leads[a as usize] != a {
                leads[a as usize] = leads[leads[a as usize] as usize];
                a = leads[a as usize];
            }
            a
        }
        let piece = |a: u32| {
            let first = self.squares[a as usize].0;
            (first / N / PIECE, first % N / PIECE)
        };
        for &Link { edge: (a, b, ..), parted } in &self.links {
            if !parted && its[a as usize] == its[b as usize] && piece(a) == piece(b) {
                let (a, b) = (end(&mut leads, a), end(&mut leads, b));
                leads[a.max(b) as usize] = a.min(b);
            }
        }
        // They lead to the first, so its region has its number by the time another asks.
        let mut region = vec![0; leads.len()];
        let mut lean = Vec::new();
        for a in 0..leads.len() {
            let first = end(&mut leads, a as u32) as usize;
            if first == a {
                region[a] = lean.len() as u32;
                lean.push(0);
            }
            region[a] = region[first];
            lean[region[a] as usize] += self.lean[a];
        }
        let mut edges: Vec<Edge> = self
            .links
            .iter()
            .map(|link| {
                (region[link.edge.0 as usize], region[link.edge.1 as usize], link.edge.2, link.edge.3)
            })
            .filter(|edge| edge.0 != edge.1)
            .map(|(a, b, nearer, far)| if a < b { (a, b, nearer, far) } else { (b, a, far, nearer) })
            .collect();
        merge(&mut edges);
        // What's outside is a region of its own, which never turns.
        let outside = lean.len() as u32;
        lean.push(-CERTAIN);
        let of = |i: usize| match self.node[i] {
            OUTSIDE => outside,
            a => region[a as usize],
        };
        let sides = std::array::from_fn(|s| {
            (Side::new(s, &self.heights, &self.geoid), Side::along(s).map(of).collect())
        });
        Answer { lean, edges, sides }
    }
}

/// Edges between the same two nodes as one. Each names the lower node first.
fn merge(edges: &mut Vec<Edge>) {
    edges.sort_unstable_by_key(|e| (e.0, e.1));
    edges.dedup_by(|next, kept| {
        let same = (next.0, next.1) == (kept.0, kept.1);
        if same {
            kept.2 += next.2;
            kept.3 += next.3;
        }
        same
    });
}

/// A tile's edge: the heights along it, those one post in, and the geoid's.
#[derive(Debug, Clone)]
struct Side {
    heights: Vec<i32>,
    behind: Vec<i32>,
    geoid: Vec<i32>,
}

impl Side {
    /// The posts of an edge: east, west, south or north.
    fn along(side: usize) -> impl Iterator<Item = usize> {
        (0..N).map(move |k| [k * N + N - 1, k * N, POSTS - N + k, k][side])
    }

    fn new(side: usize, heights: &[i32], geoid: &[i32]) -> Self {
        let inward = |i: usize| match side {
            0 => i - 1,
            1 => i + 1,
            2 => i - N,
            _ => i + N,
        };
        Self {
            heights: Self::along(side).map(|i| heights[i]).collect(),
            behind: Self::along(side).map(|i| heights[inward(i)]).collect(),
            geoid: Self::along(side).map(|i| geoid[i]).collect(),
        }
    }
}

/// What a tile's neighbors need of its own answer: regions of one survey, how much each leans,
/// the steps between them, and what lies along its edges.
#[derive(Debug, Clone)]
pub(crate) struct Answer {
    lean: Vec<i64>,
    edges: Vec<Edge>,
    sides: [(Side, Vec<u32>); 4],
}

impl Answer {
    /// Of a tile that's one survey's by its header: `its` where that's ArcticDEM.
    fn certain(heights: &[i32], geoid: &[i32], its: bool) -> Self {
        Self {
            lean: vec![if its { CERTAIN } else { -CERTAIN }],
            edges: Vec::new(),
            sides: std::array::from_fn(|s| (Side::new(s, heights, geoid), vec![0; N])),
        }
    }
}

/// A tile as it was fetched, with what it was made from.
pub(crate) struct Fetched {
    key: TileKey,
    bytes: Vec<u8>,
    heights: Vec<f32>,
    pub sources: Sources,
}

impl Fetched {
    pub fn new(key: TileKey, bytes: Vec<u8>, sources: Sources) -> Result<Self, WorldError> {
        Ok(Self { key, heights: TerrainTile::decode_mended(key, &bytes)?, bytes, sources })
    }

    /// The tile's own answer, for its neighbors. `over` is the zoom 9 tile over a shared one.
    pub fn answer(&self, geoid: &Geoid, over: Option<&TerrainTile>) -> Result<Answer, WorldError> {
        let undulation = undulation(self.key, geoid);
        if self.sources.shared() {
            return Ok(self.told_apart(&undulation, over)?.answer());
        }
        let (heights, geoid) = self.in_units(&undulation);
        Ok(Answer::certain(&heights, &geoid, self.sources.any()))
    }

    fn in_units(&self, undulation: &[f64]) -> (Vec<i32>, Vec<i32>) {
        (
            self.heights.iter().map(|&h| units(f64::from(h))).collect(),
            undulation.iter().map(|&g| units(g)).collect(),
        )
    }

    fn told_apart(&self, undulation: &[f64], over: Option<&TerrainTile>) -> Result<Shared, WorldError> {
        let over = over.ok_or(WorldError::Tile("the zoom 9 tile over it isn't here"))?;
        let (heights, geoid) = self.in_units(undulation);
        Ok(Shared::new(self.key, heights, geoid, &self.sources, over))
    }

    /// The tile with every height over the sea. A shared one needs the zoom 9 tile over it and its
    /// neighbors' answers: east, west, south and north.
    pub fn over_the_sea(
        mut self,
        geoid: &Geoid,
        over: Option<&TerrainTile>,
        beside: &[Option<Arc<Answer>>; 4],
    ) -> Result<TerrainTile, WorldError> {
        if self.sources.any() {
            let undulation = undulation(self.key, geoid);
            let its = match self.sources.shared() {
                true => self.told_apart(&undulation, over)?.settle(beside),
                false => vec![true; POSTS],
            };
            for ((h, g), its) in self.heights.iter_mut().zip(&undulation).zip(its) {
                if its {
                    *h = (f64::from(*h) - g) as f32;
                }
            }
        }
        TerrainTile::made_from(self.key, self.heights, &self.bytes)
    }
}

#[cfg(test)]
mod tests;
