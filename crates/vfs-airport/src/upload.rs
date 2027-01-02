//! Incremental GPU upload for a built airport mesh (`docs/design/m8-runways-upload.md`).
//!
//! When background building is enabled (the window), uploading a large airport's buffers in a
//! single frame can stall for 22–28 ms (`docs/design/m8-first-minutes.md`, row 5). [`StagedUpload`]
//! writes the built mesh in bounded chunks across `prepare` calls and hands back the finished
//! buffers only once every byte has been written.

use std::sync::Arc;

use vfs_render::glam::{DVec3, Vec3};
use vfs_render::{Gpu, PoolLamp, Uplight};

use crate::geometry::{self, Geometry, Light};
use crate::turf::TurfMesh;
use crate::{LightInstance, Mesh, flood_lamps, zenith};

/// Maximum bytes written to the GPU queue per `prepare` call during a background upload.
pub(crate) const UPLOAD_CHUNK_BYTES: usize = 512 * 1024;

/// `wgpu::Queue::write_buffer` requires offsets and sizes to be multiples of this.
const ALIGN: usize = wgpu::COPY_BUFFER_ALIGNMENT as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartKind {
    Vertices = 0,
    Indices = 1,
    TurfVertices = 2,
    TurfGrass = 3,
    TurfBare = 4,
    Floods = 5,
}

const PARTS: [PartKind; 6] = [
    PartKind::Vertices,
    PartKind::Indices,
    PartKind::TurfVertices,
    PartKind::TurfGrass,
    PartKind::TurfBare,
    PartKind::Floods,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub(crate) part: PartKind,
    /// Byte offset inside the destination GPU buffer.
    pub(crate) dst_offset: u64,
    /// Byte offset inside this part's source slice.
    pub(crate) src_start: usize,
    /// Exclusive end byte offset inside this part's source slice.
    pub(crate) src_end: usize,
    /// Whether this chunk is the first one for its destination buffer.
    pub(crate) first_for_buffer: bool,
}

/// Pure byte-range scheduler for staged airport buffer uploads.
#[derive(Debug, Clone)]
pub(crate) struct UploadCursor {
    sizes: [usize; 6],
    part: usize,
    offset: usize,
}

impl UploadCursor {
    pub(crate) fn new(sizes: [usize; 6]) -> Self {
        for (i, &len) in sizes.iter().enumerate() {
            assert_eq!(len % ALIGN, 0, "upload part {i} length {len} is not {ALIGN}-byte aligned");
        }
        let mut cursor = Self { sizes, part: 0, offset: 0 };
        cursor.skip_empty();
        cursor
    }

    fn skip_empty(&mut self) {
        while self.part < self.sizes.len() && self.offset >= self.sizes[self.part] {
            self.part += 1;
            self.offset = 0;
        }
    }

    pub(crate) fn is_done(&self) -> bool {
        self.part >= self.sizes.len()
    }

    /// Returns contiguous aligned chunks summing to at most `budget` bytes (rounded down to
    /// `ALIGN`). If `budget == usize::MAX`, drains all remaining parts in one call.
    pub(crate) fn next_chunks(&mut self, budget: usize) -> Vec<Chunk> {
        let mut remaining = budget - (budget % ALIGN);
        let mut out = Vec::new();
        while remaining >= ALIGN {
            self.skip_empty();
            if self.is_done() {
                break;
            }
            let part_kind = PARTS[self.part];
            let part_len = self.sizes[self.part];
            let left = part_len - self.offset;
            let take = left.min(remaining);
            let take = take - (take % ALIGN);
            if take == 0 {
                break;
            }
            let grass_len = self.sizes[PartKind::TurfGrass as usize];
            let first_for_buffer = match part_kind {
                PartKind::TurfBare => self.offset == 0 && grass_len == 0,
                _ => self.offset == 0,
            };
            let dst_offset = match part_kind {
                PartKind::TurfBare => (grass_len + self.offset) as u64,
                _ => self.offset as u64,
            };
            out.push(Chunk {
                part: part_kind,
                dst_offset,
                src_start: self.offset,
                src_end: self.offset + take,
                first_for_buffer,
            });
            self.offset += take;
            remaining -= take;
        }
        self.skip_empty();
        out
    }
}

/// Completed upload ready to swap into `AirportPass`.
pub(crate) struct CompletedUpload {
    pub(crate) generation: u64,
    pub(crate) mesh: Option<Mesh>,
}

/// An in-progress background upload of a single built airport mesh generation.
pub(crate) struct StagedUpload {
    generation: u64,
    built: Geometry,
    floods: Vec<PoolLamp>,
    cursor: UploadCursor,
    empty: bool,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    turf_vertices: Option<wgpu::Buffer>,
    turf_indices: Option<wgpu::Buffer>,
    flood_buffer: Option<wgpu::Buffer>,
}

impl StagedUpload {
    pub(crate) fn new(generation: u64, built: Geometry) -> Self {
        let empty = built.indices.is_empty() && built.turf.is_empty();
        let floods = if empty { Vec::new() } else { flood_lamps(built.anchor, &built.floods) };
        let sizes = if empty {
            [0; 6]
        } else {
            [
                std::mem::size_of_val(built.vertices.as_slice()),
                std::mem::size_of_val(built.indices.as_slice()),
                std::mem::size_of_val(built.turf.vertices.as_slice()),
                std::mem::size_of_val(built.turf.grass.as_slice()),
                std::mem::size_of_val(built.turf.bare.as_slice()),
                std::mem::size_of_val(floods.as_slice()),
            ]
        };
        Self {
            generation,
            built,
            floods,
            cursor: UploadCursor::new(sizes),
            empty,
            vertices: None,
            indices: None,
            turf_vertices: None,
            turf_indices: None,
            flood_buffer: None,
        }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    fn part_bytes<'a>(built: &'a Geometry, floods: &'a [PoolLamp], part: PartKind) -> &'a [u8] {
        match part {
            PartKind::Vertices => bytemuck::cast_slice(&built.vertices),
            PartKind::Indices => bytemuck::cast_slice(&built.indices),
            PartKind::TurfVertices => bytemuck::cast_slice(&built.turf.vertices),
            PartKind::TurfGrass => bytemuck::cast_slice(&built.turf.grass),
            PartKind::TurfBare => bytemuck::cast_slice(&built.turf.bare),
            PartKind::Floods => bytemuck::cast_slice(floods),
        }
    }

    fn create_buffer(
        device: &wgpu::Device,
        label: &str,
        size: usize,
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size.max(ALIGN) as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes up to `budget` bytes to `gpu.queue`. Returns `Some(done)` once every byte has been
    /// written (or immediately when the mesh is empty).
    pub(crate) fn step(&mut self, gpu: &Gpu, budget: usize) -> Option<CompletedUpload> {
        if self.empty {
            return Some(CompletedUpload { generation: self.generation, mesh: None });
        }
        let turf_indices_size =
            self.cursor.sizes[PartKind::TurfGrass as usize] + self.cursor.sizes[PartKind::TurfBare as usize];
        for chunk in self.cursor.next_chunks(budget) {
            let slice =
                &Self::part_bytes(&self.built, &self.floods, chunk.part)[chunk.src_start..chunk.src_end];
            let target = match chunk.part {
                PartKind::Vertices => {
                    let size = self.cursor.sizes[PartKind::Vertices as usize];
                    self.vertices.get_or_insert_with(|| {
                        Self::create_buffer(&gpu.device, "airport vertices", size, wgpu::BufferUsages::VERTEX)
                    })
                }
                PartKind::Indices => {
                    let size = self.cursor.sizes[PartKind::Indices as usize];
                    self.indices.get_or_insert_with(|| {
                        Self::create_buffer(&gpu.device, "airport indices", size, wgpu::BufferUsages::INDEX)
                    })
                }
                PartKind::TurfVertices => {
                    let size = self.cursor.sizes[PartKind::TurfVertices as usize];
                    self.turf_vertices.get_or_insert_with(|| {
                        Self::create_buffer(
                            &gpu.device,
                            "unpaved runway vertices",
                            size,
                            wgpu::BufferUsages::VERTEX,
                        )
                    })
                }
                PartKind::TurfGrass | PartKind::TurfBare => self.turf_indices.get_or_insert_with(|| {
                    Self::create_buffer(
                        &gpu.device,
                        "unpaved runway indices",
                        turf_indices_size,
                        wgpu::BufferUsages::INDEX,
                    )
                }),
                PartKind::Floods => {
                    let size = self.cursor.sizes[PartKind::Floods as usize];
                    self.flood_buffer.get_or_insert_with(|| {
                        Self::create_buffer(
                            &gpu.device,
                            "airport floodlights",
                            size,
                            wgpu::BufferUsages::VERTEX,
                        )
                    })
                }
            };
            gpu.queue.write_buffer(target, chunk.dst_offset, slice);
        }
        if !self.cursor.is_done() {
            return None;
        }
        Some(self.finish(gpu))
    }

    fn finish(&mut self, gpu: &Gpu) -> CompletedUpload {
        let vertices = self.vertices.take().unwrap_or_else(|| {
            Self::create_buffer(&gpu.device, "airport vertices", ALIGN, wgpu::BufferUsages::VERTEX)
        });
        let indices = self.indices.take().unwrap_or_else(|| {
            Self::create_buffer(&gpu.device, "airport indices", ALIGN, wgpu::BufferUsages::INDEX)
        });
        let instances = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("airport lights"),
            size: (self.built.lights.len().max(1) * size_of::<LightInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let turf = if self.built.turf.is_empty() {
            None
        } else {
            let tv = self.turf_vertices.take().expect("turf vertices uploaded");
            let ti = self.turf_indices.take().expect("turf indices uploaded");
            let grass = self.built.turf.grass.len() as u32;
            let all = grass + self.built.turf.bare.len() as u32;
            Some(TurfMesh::from_buffers(tv, ti, grass, all))
        };
        let floods = self.flood_buffer.take().map(|buf| (buf, self.floods.len() as u32));
        let anchor: DVec3 = self.built.anchor;
        let light_ups = self.built.lights.iter().map(|light| geometry::geodetic_up(light.ecef)).collect();
        let lights: Vec<Light> = std::mem::take(&mut self.built.lights);
        let uplight: Arc<[Uplight]> = self.floods.iter().map(|lamp| lamp.uplight(anchor)).collect();
        let up: Vec3 = zenith(anchor);
        CompletedUpload {
            generation: self.generation,
            mesh: Some(Mesh {
                anchor,
                vertices,
                indices,
                index_count: self.built.indices.len() as u32,
                lights,
                light_ups,
                instances,
                turf,
                floods,
                uplight,
                up,
            }),
        }
    }
}

/// Immediate single-call buffer upload used when `build_in_background` is `false`.
pub(crate) fn upload_immediate(gpu: &Gpu, built: Geometry) -> Option<Mesh> {
    if built.indices.is_empty() && built.turf.is_empty() {
        return None;
    }
    let buffer = |label, bytes: &[u8], usage| {
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes.len().max(ALIGN) as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&buffer, 0, bytes);
        buffer
    };
    let instances = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("airport lights"),
        size: (built.lights.len().max(1) * size_of::<LightInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let floods = flood_lamps(built.anchor, &built.floods);
    Some(Mesh {
        anchor: built.anchor,
        vertices: buffer(
            "airport vertices",
            bytemuck::cast_slice(&built.vertices),
            wgpu::BufferUsages::VERTEX,
        ),
        indices: buffer("airport indices", bytemuck::cast_slice(&built.indices), wgpu::BufferUsages::INDEX),
        index_count: built.indices.len() as u32,
        light_ups: built.lights.iter().map(|light| geometry::geodetic_up(light.ecef)).collect(),
        lights: built.lights,
        instances,
        turf: TurfMesh::new(gpu, &built.turf),
        floods: crate::flood_buffer(gpu, &floods),
        uplight: floods.iter().map(|lamp| lamp.uplight(built.anchor)).collect(),
        up: zenith(built.anchor),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pattern(seed: u8, len: usize) -> Vec<u8> {
        (0..len).map(|i| seed.wrapping_add((i * 31 + (i >> 8) * 17) as u8)).collect()
    }

    /// Gate RU1: chunks never exceed `budget`, stay 4-byte aligned, have zero gaps or overlaps,
    /// and reassemble every part (including `turf_grass ++ turf_bare`) bit-for-bit.
    #[test]
    fn ru1_chunks_are_bounded_aligned_and_exact() {
        let parts = [
            pattern(1, UPLOAD_CHUNK_BYTES * 2 + 12_348), // Vertices (> 2 chunks)
            pattern(2, UPLOAD_CHUNK_BYTES + 400),        // Indices (> 1 chunk)
            pattern(3, 80_000),                          // TurfVertices
            pattern(4, 12_000),                          // TurfGrass
            pattern(5, 20_000),                          // TurfBare
            pattern(6, 4_096),                           // Floods
        ];
        let sizes = parts.each_ref().map(Vec::len);
        let mut cursor = UploadCursor::new(sizes);
        let mut out = [
            vec![0u8; sizes[0]],
            vec![0u8; sizes[1]],
            vec![0u8; sizes[2]],
            vec![0u8; sizes[3] + sizes[4]],
            vec![0u8; sizes[5]],
        ];
        let mut steps = 0;
        while !cursor.is_done() {
            let chunks = cursor.next_chunks(UPLOAD_CHUNK_BYTES);
            assert!(!chunks.is_empty(), "made no progress while not done");
            let step_bytes: usize = chunks.iter().map(|c| c.src_end - c.src_start).sum();
            assert!(
                (1..=UPLOAD_CHUNK_BYTES).contains(&step_bytes),
                "step wrote {step_bytes} bytes (budget {UPLOAD_CHUNK_BYTES})"
            );
            for chunk in chunks {
                let len = chunk.src_end - chunk.src_start;
                assert!(len > 0 && len % ALIGN == 0, "unaligned chunk len {len}");
                assert_eq!(chunk.dst_offset % ALIGN as u64, 0, "unaligned dst offset {}", chunk.dst_offset);
                let src = &parts[chunk.part as usize][chunk.src_start..chunk.src_end];
                let dst_slot = match chunk.part {
                    PartKind::Vertices => &mut out[0],
                    PartKind::Indices => &mut out[1],
                    PartKind::TurfVertices => &mut out[2],
                    PartKind::TurfGrass | PartKind::TurfBare => &mut out[3],
                    PartKind::Floods => &mut out[4],
                };
                let start = chunk.dst_offset as usize;
                dst_slot[start..start + len].copy_from_slice(src);
            }
            steps += 1;
        }
        assert!(steps >= 4, "expected multiple frames, got {steps}");
        assert_eq!(out[0], parts[0], "vertices mismatch");
        assert_eq!(out[1], parts[1], "indices mismatch");
        assert_eq!(out[2], parts[2], "turf vertices mismatch");
        let mut expected_turf_idx = parts[3].clone();
        expected_turf_idx.extend_from_slice(&parts[4]);
        assert_eq!(out[3], expected_turf_idx, "turf indices mismatch");
        assert_eq!(out[4], parts[5], "floods mismatch");
    }

    /// Gate RU1 edge case: empty `turf_grass` with non-empty `turf_bare` still writes `turf_bare`
    /// at offset 0 and marks it `first_for_buffer`.
    #[test]
    fn ru1_turf_bare_without_grass_starts_at_zero() {
        let mut cursor = UploadCursor::new([0, 0, 16, 0, 24, 0]);
        let chunks = cursor.next_chunks(UPLOAD_CHUNK_BYTES);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].part, PartKind::TurfVertices);
        assert_eq!(chunks[1].part, PartKind::TurfBare);
        assert_eq!(chunks[1].dst_offset, 0);
        assert!(chunks[1].first_for_buffer);
        assert!(cursor.is_done());
    }

    /// Gate RU1 edge case: non-empty `turf_grass` followed by `turf_bare` offsets `turf_bare`
    /// immediately after `turf_grass` and marks only `turf_grass` as `first_for_buffer`.
    #[test]
    fn ru1_turf_bare_follows_grass_at_exact_offset() {
        let mut cursor = UploadCursor::new([0, 0, 16, 12, 24, 0]);
        let chunks = cursor.next_chunks(UPLOAD_CHUNK_BYTES);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[1].part, PartKind::TurfGrass);
        assert_eq!(chunks[1].dst_offset, 0);
        assert!(chunks[1].first_for_buffer);
        assert_eq!(chunks[2].part, PartKind::TurfBare);
        assert_eq!(chunks[2].dst_offset, 12);
        assert!(!chunks[2].first_for_buffer);
        assert!(cursor.is_done());
    }

    /// Gate RU1 on a KJFK-scale synthetic mesh (approx. 10 MB total): confirm step count and cap.
    #[test]
    fn ru1_kjfk_scale_budget_report() {
        let sizes = [6_000_000, 3_000_000, 0, 0, 0, 48_000];
        let mut cursor = UploadCursor::new(sizes);
        let (mut steps, mut peak, mut total) = (0usize, 0usize, 0usize);
        while !cursor.is_done() {
            let bytes: usize =
                cursor.next_chunks(UPLOAD_CHUNK_BYTES).iter().map(|c| c.src_end - c.src_start).sum();
            peak = peak.max(bytes);
            total += bytes;
            steps += 1;
        }
        assert_eq!(total, sizes.iter().sum::<usize>());
        assert!(peak <= UPLOAD_CHUNK_BYTES);
        assert_eq!(steps, total.div_ceil(UPLOAD_CHUNK_BYTES));
        println!("RU1: {total} bytes uploaded in {steps} frames, peak {peak} bytes/frame");
    }
}
