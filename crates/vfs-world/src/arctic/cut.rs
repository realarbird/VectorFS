//! The labels that cost least: a minimum cut, by push-relabel.

use std::collections::VecDeque;

/// Between two nodes: the cost where only the first is ArcticDEM's, and where only the second is.
pub(super) type Edge = (u32, u32, i64, i64);

const NOWHERE: u32 = u32::MAX;

/// A cost of `first` where a node `a` is ArcticDEM's and `b` isn't, and of `second` the other way
/// round, either of them under 0. The part that's under 0 moves to the nodes' own leanings, which
/// changes every choice's total alike.
pub(super) fn join(edges: &mut Vec<Edge>, lean: &mut [i64], (a, b, first, second): Edge) {
    let moved = if first < 0 { first } else { -second.min(0) };
    lean[a as usize] -= moved;
    lean[b as usize] += moved;
    let (first, second) = (first - moved, second + moved);
    if first > 0 || second > 0 {
        edges.push((a, b, first, second));
    }
}

/// Which nodes are ArcticDEM's. `lean` is how much less it costs a node to be than not.
///
/// Leanings over 0 are pushed along the edges toward those under 0, the nearest first, as far as
/// the edges' costs let them. The nodes that can't reach one under 0 in the end are ArcticDEM's.
pub(super) fn cut(edges: &[Edge], mut lean: Vec<i64>) -> Vec<bool> {
    let n = lean.len();
    let mut first = vec![0_u32; n + 1];
    for e in edges {
        first[e.0 as usize + 1] += 1;
        first[e.1 as usize + 1] += 1;
    }
    for i in 0..n {
        first[i + 1] += first[i];
    }
    let mut at = first[..n].to_vec();
    // Each edge both ways: where it goes, the room left on it, and its other half.
    let mut to = vec![0_u32; edges.len() * 2];
    let mut room = vec![0_i64; edges.len() * 2];
    let mut back = vec![0_u32; edges.len() * 2];
    for &(a, b, ab, ba) in edges {
        let (i, j) = (at[a as usize], at[b as usize]);
        at[a as usize] += 1;
        at[b as usize] += 1;
        (to[i as usize], room[i as usize], back[i as usize]) = (b, ab, j);
        (to[j as usize], room[j as usize], back[j as usize]) = (a, ba, i);
    }
    let out = |a: usize| first[a] as usize..first[a + 1] as usize;
    let mut height = vec![NOWHERE; n];
    let mut queue = VecDeque::new();
    let mut waiting = vec![false; n];
    loop {
        // How many edges with room each node is from one that leans the other way.
        height.fill(NOWHERE);
        waiting.fill(false);
        queue.clear();
        for i in (0..n).filter(|&i| lean[i] < 0) {
            height[i] = 0;
            queue.push_back(i as u32);
        }
        while let Some(b) = queue.pop_front() {
            for e in out(b as usize) {
                let a = to[e] as usize;
                if height[a] == NOWHERE && room[back[e] as usize] > 0 {
                    height[a] = height[b as usize] + 1;
                    queue.push_back(a as u32);
                }
            }
        }
        at.copy_from_slice(&first[..n]);
        for i in (0..n).filter(|&i| lean[i] > 0 && height[i] != NOWHERE) {
            waiting[i] = true;
            queue.push_back(i as u32);
        }
        if queue.is_empty() {
            return height.iter().map(|&h| h == NOWHERE).collect();
        }
        let mut lifted = 0;
        while let Some(a) = queue.pop_front() {
            let a = a as usize;
            waiting[a] = false;
            while lean[a] > 0 && height[a] != NOWHERE {
                if at[a] == first[a + 1] {
                    // Nowhere lower to push to: up to one over the lowest neighbor with room.
                    let low = out(a).filter(|&e| room[e] > 0).map(|e| height[to[e] as usize]).min();
                    height[a] = low.filter(|&h| (h as usize) < n).map_or(NOWHERE, |h| h + 1);
                    at[a] = first[a];
                    lifted += 1;
                    continue;
                }
                let e = at[a] as usize;
                let b = to[e] as usize;
                if room[e] > 0 && height[b] != NOWHERE && height[a] == height[b] + 1 {
                    let moved = lean[a].min(room[e]);
                    room[e] -= moved;
                    room[back[e] as usize] += moved;
                    lean[a] -= moved;
                    lean[b] += moved;
                    if lean[b] > 0 && !waiting[b] {
                        waiting[b] = true;
                        queue.push_back(b as u32);
                    }
                } else {
                    at[a] += 1;
                }
            }
            // The heights go stale, so they're worked out afresh every so often.
            if lifted > n / 2 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against every choice there is, on small graphs made at random.
    #[test]
    fn no_choice_costs_less() {
        let mut seed = 7_u64;
        let mut draw = |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for _ in 0..400 {
            let n = 2 + draw(9) as usize;
            let mut lean: Vec<i64> = (0..n).map(|_| draw(41) as i64 - 20).collect();
            let given: Vec<Edge> = (0..draw(24))
                .map(|_| (draw(n as u64) as u32, draw(n as u64) as u32, draw(30) as i64 - 8, draw(30) as i64))
                .filter(|e| e.0 != e.1)
                .collect();
            let cost = |lean: &[i64], choice: &dyn Fn(usize) -> bool| -> i64 {
                let steps = given.iter().map(|e| match (choice(e.0 as usize), choice(e.1 as usize)) {
                    (true, false) => e.2,
                    (false, true) => e.3,
                    _ => 0,
                });
                steps.sum::<i64>() - (0..n).filter(|&i| choice(i)).map(|i| lean[i]).sum::<i64>()
            };
            let asked = lean.clone();
            // Only a step whose two costs don't add to less than nothing can be cut.
            if given.iter().any(|e| e.2 + e.3 < 0) {
                continue;
            }
            let least = (0..1_u32 << n).map(|c| cost(&asked, &|i| c >> i & 1 == 1)).min().unwrap();
            let mut edges = Vec::new();
            for &e in &given {
                join(&mut edges, &mut lean, e);
            }
            let found = cut(&edges, lean);
            assert_eq!(cost(&asked, &|i| found[i]), least, "{given:?} {asked:?}");
        }
    }
}
