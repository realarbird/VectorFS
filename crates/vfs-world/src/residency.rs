//! What stays in a bounded store of tiles, on the graphics card or in memory: the nearest.
use crate::tiles::TileKey;

/// Plan an admission atomically: only farther residents can be displaced, farthest first.
/// `used` and `residents` exclude the tile being replaced. No eviction occurs if it cannot fit.
pub fn make_room(
    used: usize,
    limit: usize,
    incoming: TileKey,
    bytes: usize,
    distance: f64,
    residents: impl IntoIterator<Item = (TileKey, usize, f64)>,
) -> Option<Vec<TileKey>> {
    if bytes > limit {
        return None;
    }
    if used + bytes <= limit {
        return Some(Vec::new());
    }
    let mut farther: Vec<_> = residents
        .into_iter()
        .filter(|(k, _, d)| d.total_cmp(&distance).then(k.cmp(&incoming)).is_gt())
        .collect();
    farther.sort_by(|a, b| b.2.total_cmp(&a.2).then(b.0.cmp(&a.0)));
    let mut remaining = used;
    let mut remove = Vec::new();
    for (key, size, _) in farther {
        remaining -= size;
        remove.push(key);
        if remaining + bytes <= limit {
            return Some(remove);
        }
    }
    None
}
