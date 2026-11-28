//! Land cover for the near-ground detail: ESA WorldCover's classes (vfs-world's `landcover`) as one
//! 8-bit integer texture a zoom-13 tile, which a node at zoom 13 or deeper reads through the window
//! of it that it covers. Coarser nodes, and any before their tile arrives, read no data, which
//! leaves the detail as it was without land cover.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use vfs_render::{Gpu, Pace};
use vfs_world::error::WorldError;
use vfs_world::landcover::{CLASS_SIZE, CLASS_ZOOM, LandCoverTile, class};
use vfs_world::stream::{Backoff, Fetcher, ancestor};
use vfs_world::tiles::TileKey;

/// Textures kept resident (64 KB each); least recently drawn go first.
const BUDGET: usize = 256;
/// Uploads a frame at 60 frames a second, and the most in one however long since the last.
const UPLOADS_PER_FRAME: usize = 4;
const MAX_UPLOADS: usize = 32;

struct Resident {
    group: wgpu::BindGroup,
    last_used: u64,
}

pub struct LandCover {
    /// None in tests and offline: every node reads no data.
    fetcher: Option<Fetcher<LandCoverTile>>,
    arrived: Vec<(TileKey, Result<LandCoverTile, WorldError>)>,
    queued: HashSet<TileKey>,
    textures: HashMap<TileKey, Resident>,
    backoff: Backoff,
    pace: Pace,
    layout: wgpu::BindGroupLayout,
    /// One texel of no data, for nodes without land cover.
    pub neutral: wgpu::BindGroup,
}

impl LandCover {
    /// Land cover fetched from WorldCover, cached under `cache_root/worldcover` when there is one.
    pub fn new(gpu: &Gpu, cache_root: Option<PathBuf>) -> Self {
        Self::with(gpu, Some(vfs_world::landcover::fetcher(cache_root, 2)))
    }

    /// Land cover that never fetches: every node reads no data.
    #[cfg(test)]
    pub(crate) fn offline(gpu: &Gpu) -> Self {
        Self::with(gpu, None)
    }

    fn with(gpu: &Gpu, fetcher: Option<Fetcher<LandCoverTile>>) -> Self {
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain land cover"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Uint,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let neutral = group(gpu, &layout, 1, &[class::NO_DATA]);
        Self {
            fetcher,
            arrived: Vec::new(),
            queued: HashSet::new(),
            textures: HashMap::new(),
            backoff: Backoff::default(),
            pace: Pace::default(),
            layout,
            neutral,
        }
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The land-cover tile a node draws, with `[scale, scale, offset_u, offset_v]` mapping the
    /// node's 0..1 texture coordinates into it; `None` above zoom 13 or before it arrives.
    pub fn window(&self, key: TileKey) -> Option<(TileKey, [f32; 4])> {
        if key.z < CLASS_ZOOM {
            return None;
        }
        let source = ancestor(key, CLASS_ZOOM);
        self.textures.contains_key(&source).then(|| {
            let depth = key.z - source.z;
            let scale = 1.0 / f64::from(1_u32 << depth);
            let u = f64::from(key.x - (source.x << depth)) * scale;
            let v = f64::from(key.y - (source.y << depth)) * scale;
            (source, [scale as f32, scale as f32, u as f32, v as f32])
        })
    }

    pub fn group(&self, key: TileKey) -> Option<&wgpu::BindGroup> {
        self.textures.get(&key).map(|r| &r.group)
    }

    pub fn touch(&mut self, key: TileKey, frame: u64) {
        if let Some(resident) = self.textures.get_mut(&key) {
            resident.last_used = frame;
        }
    }

    /// The land-cover tile a node at `key` would like, if there is one to fetch: not resident, not
    /// waiting to upload, and not backing off.
    pub fn missing(&self, key: TileKey) -> Option<TileKey> {
        if key.z < CLASS_ZOOM || self.fetcher.is_none() {
            return None;
        }
        let wanted = ancestor(key, CLASS_ZOOM);
        (!self.textures.contains_key(&wanted)
            && !self.queued.contains(&wanted)
            && self.backoff.may_ask(wanted)
            && !self.backoff.gave_up(wanted))
        .then_some(wanted)
    }

    pub fn want(&self, keys: Vec<(TileKey, f32)>) {
        if let Some(fetcher) = &self.fetcher {
            fetcher.want(keys);
        }
    }

    /// Tiles arrived and waiting to upload.
    pub fn uploading(&self) -> usize {
        self.arrived.len()
    }

    /// Uploads what has arrived, paced, and evicts the least recently drawn over the budget.
    pub fn pump(&mut self, gpu: &Gpu, frame: u64) {
        for (key, result) in self.fetcher.as_ref().map(Fetcher::poll).unwrap_or_default() {
            if !self.textures.contains_key(&key) && self.queued.insert(key) {
                self.arrived.push((key, result));
            }
        }
        let count = self.arrived.len().min(self.pace.next(UPLOADS_PER_FRAME, MAX_UPLOADS));
        for (key, result) in self.arrived.drain(..count) {
            self.queued.remove(&key);
            match result {
                Ok(tile) => {
                    let group = group(gpu, &self.layout, CLASS_SIZE as u32, &tile.classes);
                    self.textures.insert(key, Resident { group, last_used: frame });
                    self.backoff.succeeded(key);
                }
                Err(error) => {
                    log::debug!("land cover {} failed: {error}", key.name());
                    self.backoff.failed(key);
                }
            }
        }
        if self.textures.len() > BUDGET {
            let mut ages: Vec<(u64, TileKey)> =
                self.textures.iter().map(|(k, r)| (r.last_used, *k)).collect();
            ages.sort_unstable();
            for (last_used, key) in ages.into_iter().take(self.textures.len() - BUDGET) {
                if last_used + 2 < frame {
                    self.textures.remove(&key);
                }
            }
        }
    }

    /// Takes a tile as if it had arrived, for tests.
    #[cfg(test)]
    pub(crate) fn insert(&mut self, gpu: &Gpu, tile: LandCoverTile) {
        let group = group(gpu, &self.layout, CLASS_SIZE as u32, &tile.classes);
        self.textures.insert(tile.key, Resident { group, last_used: 0 });
    }
}

/// A `size` squared texture of classes as a bind group.
fn group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, size: u32, classes: &[u8]) -> wgpu::BindGroup {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain land cover"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        classes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size), rows_per_image: Some(size) },
        wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain land cover"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }],
    })
}
