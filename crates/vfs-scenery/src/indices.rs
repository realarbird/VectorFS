use crate::BuildingVertex;
use foldhash::fast::RandomState;
use std::collections::HashMap;

/// GPU-ready indices, u16, in chunks of at most 65 536 vertices: each chunk's indices count from its
/// first vertex, and it is drawn with the vertex buffer bound from there (`chunks`). A tile of more
/// vertices had taken u32 indices, a fifth of its mesh's bytes on the GPU: round KBOS 31 tiles,
/// 22.5 MiB of indices. Indexing is omitted when it would increase payload.
#[derive(Debug, Default)]
pub enum BuildingIndices {
    #[default]
    None,
    U16 {
        data: Vec<u16>,
        count: usize,
        /// Each chunk's first index and first vertex, in order; the first is (0, 0).
        chunks: Vec<(u32, u32)>,
    },
}
impl BuildingIndices {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::None => &[],
            Self::U16 { data, .. } => bytemuck::cast_slice(data),
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Self::None => 0,
            Self::U16 { count, .. } => *count,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Each chunk's first index and first vertex; none when not indexed.
    pub fn chunks(&self) -> &[(u32, u32)] {
        match self {
            Self::None => &[],
            Self::U16 { chunks, .. } => chunks,
        }
    }
    /// The vertex element `index` draws.
    pub(crate) fn at(&self, index: usize) -> usize {
        match self {
            Self::None => index,
            Self::U16 { data, chunks, .. } => {
                let chunk = chunks.partition_point(|&(first, _)| first as usize <= index) - 1;
                chunks[chunk].1 as usize + usize::from(data[index])
            }
        }
    }
    pub(crate) fn capacity_bytes(&self) -> usize {
        match self {
            Self::None => 0,
            Self::U16 { data, chunks, .. } => data.capacity() * 2 + chunks.capacity() * 8,
        }
    }
}
/// The most vertices a chunk's u16 indices reach.
const CHUNK_VERTICES: usize = u16::MAX as usize + 1;
/// Index exact packed vertex bytes, retaining hard edges/material boundaries. Positions remain f32.
/// Output order follows the input, independent of the hash table's random seed. The table is sized
/// for every vertex up front and hashes with foldhash (seeded per process, as std's is): growing it
/// and SipHash were most of the time this took, a third of a tile's build. A new chunk starts at a
/// triangle whose new vertices would take its chunk past `CHUNK_VERTICES`; vertices it shares with
/// the chunk before are stored again.
pub(crate) fn compact(vertices: &mut Vec<BuildingVertex>) -> BuildingIndices {
    let mut unique: Vec<BuildingVertex> = Vec::new();
    let mut indices: Vec<u16> = Vec::with_capacity(vertices.len());
    let mut chunks = vec![(0_u32, 0_u32)];
    let mut table: HashMap<[u32; 5], u16, RandomState> =
        HashMap::with_capacity_and_hasher(vertices.len().min(CHUNK_VERTICES), RandomState::default());
    for (t, triangle) in vertices.chunks(3).enumerate() {
        // On the stack: a tile's compaction runs for each of up to 131 072 triangles.
        let mut held = [[0_u32; 5]; 3];
        for (key, &vertex) in held.iter_mut().zip(triangle) {
            *key = bytemuck::cast(vertex);
        }
        let keys = &held[..triangle.len()];
        let new = (0..keys.len())
            .filter(|&i| !table.contains_key(&keys[i]) && !keys[..i].contains(&keys[i]))
            .count();
        let base = chunks.last().map_or(0, |c| c.1 as usize);
        if unique.len() - base + new > CHUNK_VERTICES {
            chunks.push(((t * 3) as u32, unique.len() as u32));
            table.clear();
        }
        let base = chunks.last().map_or(0, |c| c.1 as usize);
        for (&vertex, &key) in triangle.iter().zip(keys) {
            let local = *table.entry(key).or_insert_with(|| {
                unique.push(vertex);
                (unique.len() - 1 - base) as u16
            });
            indices.push(local);
        }
    }
    let index_bytes = indices.len().next_multiple_of(2) * 2;
    if unique.len() * size_of::<BuildingVertex>() + index_bytes
        >= vertices.len() * size_of::<BuildingVertex>()
    {
        return BuildingIndices::None;
    }
    *vertices = unique;
    let count = indices.len();
    if !indices.len().is_multiple_of(2) {
        indices.push(0);
    } // queue.write_buffer requires four-byte alignment
    BuildingIndices::U16 { data: indices, count, chunks }
}
