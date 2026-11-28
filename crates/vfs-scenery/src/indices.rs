use crate::BuildingVertex;
use foldhash::fast::RandomState;
use std::collections::HashMap;

/// GPU-ready indices. Small meshes use u16; indexing is omitted when it would increase payload.
#[derive(Debug, Default)]
pub enum BuildingIndices {
    #[default]
    None,
    U16 {
        data: Vec<u16>,
        count: usize,
    },
    U32(Vec<u32>),
}
impl BuildingIndices {
    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Self::None => &[],
            Self::U16 { data, .. } => bytemuck::cast_slice(data),
            Self::U32(v) => bytemuck::cast_slice(v),
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Self::None => 0,
            Self::U16 { count, .. } => *count,
            Self::U32(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub(crate) fn at(&self, index: usize) -> usize {
        match self {
            Self::None => index,
            Self::U16 { data, .. } => usize::from(data[index]),
            Self::U32(v) => v[index] as usize,
        }
    }
    pub(crate) fn capacity_bytes(&self) -> usize {
        match self {
            Self::None => 0,
            Self::U16 { data, .. } => data.capacity() * 2,
            Self::U32(v) => v.capacity() * 4,
        }
    }
}
/// Index exact packed vertex bytes, retaining hard edges/material boundaries. Positions remain f32.
/// Output order follows the input, independent of the hash table's random seed. The table is sized
/// for every vertex up front and hashes with foldhash (seeded per process, as std's is): growing it
/// and SipHash were most of the time this took, a third of a tile's build.
pub(crate) fn compact(vertices: &mut Vec<BuildingVertex>) -> BuildingIndices {
    let mut unique = Vec::new();
    let mut indices = Vec::with_capacity(vertices.len());
    let mut table: HashMap<[u32; 5], u32, RandomState> =
        HashMap::with_capacity_and_hasher(vertices.len(), RandomState::default());
    for &vertex in vertices.iter() {
        let key = bytemuck::cast(vertex);
        let index = *table.entry(key).or_insert_with(|| {
            let index = unique.len() as u32;
            unique.push(vertex);
            index
        });
        indices.push(index);
    }
    let width = if unique.len() <= usize::from(u16::MAX) + 1 { 2 } else { 4 };
    let index_bytes = if width == 2 { indices.len().next_multiple_of(2) * 2 } else { indices.len() * 4 };
    if unique.len() * size_of::<BuildingVertex>() + index_bytes
        >= vertices.len() * size_of::<BuildingVertex>()
    {
        return BuildingIndices::None;
    }
    *vertices = unique;
    if width == 2 {
        let count = indices.len();
        let mut data = Vec::with_capacity(count.next_multiple_of(2));
        data.extend(indices.into_iter().map(|i| i as u16));
        if data.len() % 2 != 0 {
            data.push(0);
        } // queue.write_buffer requires four-byte alignment
        BuildingIndices::U16 { data, count }
    } else {
        BuildingIndices::U32(indices)
    }
}
