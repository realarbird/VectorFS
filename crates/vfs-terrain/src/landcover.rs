//! Land cover for the near-ground detail: ESA WorldCover's classes (vfs-world's `landcover`) as one
//! 8-bit integer texture a zoom-13 tile, which a node at zoom 13 or deeper reads through the window
//! of it that it covers. Coarser nodes, and any before their tile arrives, read no data, which
//! leaves the detail as it was without land cover.
//!
//! With it, in the same bind group, the detail materials: the CC0 sets `assets-src/terrain/` lists,
//! baked by vfs-bake into `$VFS_ASSETS_OUT/terrain/detail.ktx2`, a layer for each kind of ground,
//! each the structure of its set (its luminance over its mean, and its normal), 128 meaning no
//! change. Without that file every layer is one texel of no change.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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

/// The detail materials' layers, in the order `assets-src/terrain/detail.toml` lists them, vfs-bake
/// writes them and terrain.wgsl's `cover_layer` reads them. A baked texture whose layers are named
/// otherwise is not used.
pub const DETAIL_LAYERS: [&str; 8] =
    ["grass", "forest floor", "dirt and stones", "dry soil", "fine gravel", "stony ground", "snow", "moss"];

/// The detail materials as the shader reads them.
struct Detail {
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

/// A baked detail texture's pixels across and its levels, largest first, each all its layers in
/// order: an `R8G8B8A8_UNORM` KTX2 array of [`DETAIL_LAYERS`], named so in its `vfs.layers`, square,
/// with every mip down to one texel.
pub(crate) fn read_detail(bytes: &[u8]) -> Result<(u32, Vec<Vec<u8>>), String> {
    let reader = ktx2::Reader::new(bytes).map_err(|e| format!("not KTX2: {e:?}"))?;
    let header = reader.header();
    if header.format != Some(ktx2::Format::R8G8B8A8_UNORM) || header.supercompression_scheme.is_some() {
        return Err("not uncompressed RGBA8".into());
    }
    let size = header.pixel_width;
    if size == 0 || size != header.pixel_height || !size.is_power_of_two() || size > 4096 {
        return Err(format!("{size} by {} is not a square power of two", header.pixel_height));
    }
    if header.layer_count as usize != DETAIL_LAYERS.len() || header.face_count != 1 || header.pixel_depth != 0
    {
        return Err(format!("{} layers, not {}", header.layer_count, DETAIL_LAYERS.len()));
    }
    let names = reader
        .key_value_data()
        .find(|(key, _)| *key == "vfs.layers")
        .map(|(_, value)| String::from_utf8_lossy(value).trim_end_matches('\0').to_owned());
    if names.as_deref() != Some(DETAIL_LAYERS.join(",").as_str()) {
        return Err(format!("layers {names:?}, not {}", DETAIL_LAYERS.join(",")));
    }
    if header.level_count != size.ilog2() + 1 {
        return Err(format!("{} levels, not every mip", header.level_count));
    }
    let levels: Vec<Vec<u8>> = reader.levels().map(|level| level.data.to_vec()).collect();
    for (level, data) in levels.iter().enumerate() {
        let side = (size >> level) as usize;
        if data.len() != side * side * 4 * DETAIL_LAYERS.len() {
            return Err(format!("level {level} is {} bytes", data.len()));
        }
    }
    Ok((size, levels))
}

impl Detail {
    /// The baked materials under `assets_out`, or no change where there are none or they are not
    /// as the shader expects.
    fn load(gpu: &Gpu, assets_out: Option<&Path>) -> Self {
        let Some(path) = assets_out.map(|a| a.join("terrain/detail.ktx2")) else {
            return Self::neutral(gpu);
        };
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| read_detail(&b)) {
            Ok((size, levels)) => {
                log::info!("terrain detail materials: {}", path.display());
                Self::upload(gpu, size, &levels)
            }
            Err(error) => {
                log::warn!("terrain detail materials {}: {error}; procedural detail only", path.display());
                Self::neutral(gpu)
            }
        }
    }

    /// One texel of no change in every layer.
    fn neutral(gpu: &Gpu) -> Self {
        let level = [128, 128, 128, 255].repeat(DETAIL_LAYERS.len());
        Self::upload(gpu, 1, &[level])
    }

    fn upload(gpu: &Gpu, size: u32, levels: &[Vec<u8>]) -> Self {
        let layers = DETAIL_LAYERS.len() as u32;
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain detail materials"),
            size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: layers },
            mip_level_count: levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, data) in levels.iter().enumerate() {
            let side = (size >> level).max(1);
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: Some(side),
                },
                wgpu::Extent3d { width: side, height: side, depth_or_array_layers: layers },
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain detail materials"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        Self { view, sampler }
    }
}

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
    /// The last failure's text (m8-data-status.md).
    last_error: Option<String>,
    pace: Pace,
    layout: wgpu::BindGroupLayout,
    detail: Detail,
    /// One texel of no data, for nodes without land cover.
    pub neutral: wgpu::BindGroup,
}

impl LandCover {
    /// Land cover fetched from WorldCover, cached under `cache_root/worldcover` when there is one
    /// and read from the seed under `seed_root` on a cache miss (m8-offline-seed.md), with the
    /// detail materials baked under `assets_out` when they are there.
    pub fn new(
        gpu: &Gpu,
        cache_root: Option<PathBuf>,
        seed_root: Option<PathBuf>,
        assets_out: Option<&Path>,
    ) -> Self {
        let fetcher = vfs_world::landcover::fetcher(cache_root, seed_root, 2);
        Self::with(gpu, Some(fetcher), Detail::load(gpu, assets_out))
    }

    /// Land cover that never fetches: every node reads no data, and no detail materials.
    #[cfg(test)]
    pub(crate) fn offline(gpu: &Gpu) -> Self {
        Self::with(gpu, None, Detail::neutral(gpu))
    }

    /// Land cover that never fetches, with detail materials of `size` pixels from `levels`.
    #[cfg(test)]
    pub(crate) fn offline_with_detail(gpu: &Gpu, size: u32, levels: &[Vec<u8>]) -> Self {
        Self::with(gpu, None, Detail::upload(gpu, size, levels))
    }

    fn with(gpu: &Gpu, fetcher: Option<Fetcher<LandCoverTile>>, detail: Detail) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain land cover"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let neutral = group(gpu, &layout, &detail, 1, &[class::NO_DATA]);
        Self {
            fetcher,
            arrived: Vec::new(),
            queued: HashSet::new(),
            textures: HashMap::new(),
            backoff: Backoff::default(),
            last_error: None,
            pace: Pace::default(),
            layout,
            detail,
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
            && self.backoff.may_ask(wanted))
        .then_some(wanted)
    }

    /// The land-cover tile a node at `key` would like, if it failed since it last succeeded and
    /// isn't resident: missing data, whether or not its retry is due (m8-data-status.md).
    pub fn failing(&self, key: TileKey) -> Option<TileKey> {
        if key.z < CLASS_ZOOM {
            return None;
        }
        let wanted = ancestor(key, CLASS_ZOOM);
        (!self.textures.contains_key(&wanted) && self.backoff.failing(wanted)).then_some(wanted)
    }

    /// The last failure's text.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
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
                    let group = group(gpu, &self.layout, &self.detail, CLASS_SIZE as u32, &tile.classes);
                    self.textures.insert(key, Resident { group, last_used: frame });
                    self.backoff.succeeded(key);
                }
                Err(error) => {
                    log::debug!("land cover {} failed: {error}", key.name());
                    self.last_error = Some(error.to_string());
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
        let group = group(gpu, &self.layout, &self.detail, CLASS_SIZE as u32, &tile.classes);
        self.textures.insert(tile.key, Resident { group, last_used: 0 });
    }
}

/// A `size` squared texture of classes as a bind group, with the detail materials.
fn group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    detail: &Detail,
    size: u32,
    classes: &[u8],
) -> wgpu::BindGroup {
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
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&detail.view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&detail.sampler) },
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vfs_bake::detail::{self, Rgb};

    /// Detail layers as vfs-bake makes them: each 512 across, stripes of two greys some 64 pixels
    /// wide (20 cm on the ground), a little wider each layer.
    pub(crate) fn layers(names: &[&str]) -> Vec<(String, Vec<u8>)> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let side = detail::SIZE;
                let width = 64 + 8 * i as u32;
                let pixels = (0..side * side)
                    .flat_map(|p| if (p % side / width).is_multiple_of(2) { [40; 3] } else { [200; 3] })
                    .collect();
                let flat =
                    Rgb { width: side, height: side, pixels: [128, 128, 255].repeat((side * side) as usize) };
                (name.to_string(), detail::layer(&Rgb { width: side, height: side, pixels }, &flat).unwrap())
            })
            .collect()
    }

    #[test]
    fn a_baked_detail_texture_is_read_as_its_layers_and_levels() {
        let bytes = detail::bake(&layers(&DETAIL_LAYERS)).unwrap();
        let (size, levels) = read_detail(&bytes).unwrap();
        assert_eq!((size, levels.len()), (512, 10));
        assert_eq!(levels[0].len(), 512 * 512 * 4 * DETAIL_LAYERS.len());
        assert_eq!(levels[9].len(), 4 * DETAIL_LAYERS.len());
    }

    #[test]
    fn a_detail_texture_not_made_for_this_shader_is_refused() {
        let mut renamed = DETAIL_LAYERS;
        renamed.swap(0, 1);
        let wrong_order = detail::bake(&layers(&renamed)).unwrap();
        assert!(read_detail(&wrong_order).unwrap_err().contains("layers"));
        let too_few = detail::bake(&layers(&DETAIL_LAYERS[..7])).unwrap();
        assert!(read_detail(&too_few).unwrap_err().contains("7 layers"));
        assert!(read_detail(b"not a texture").is_err());
        // A colour texture from the same tool is not one either.
        let color = vfs_bake::texture::Image::new(4, 4, vec![200; 64]).unwrap();
        let other = vfs_bake::texture::bake(color, vfs_bake::texture::TextureKind::Color).unwrap();
        assert!(read_detail(&other).unwrap_err().contains("RGBA8"));
    }

    /// m8-data-status.md, gate 1: a land-cover tile is failing from a failed result to a resident
    /// copy, and one that never failed isn't, while it waits to upload.
    #[test]
    fn a_land_cover_tile_is_failing_from_a_failure_until_a_copy_is_resident() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let mut cover = LandCover::offline(gpu);
        let key = TileKey::new(CLASS_ZOOM, 300, 700).unwrap();
        let never = TileKey::new(CLASS_ZOOM, 301, 700).unwrap();
        let child = TileKey::new(CLASS_ZOOM + 2, 1200, 2800).unwrap();
        let coarse = TileKey::new(CLASS_ZOOM - 1, 150, 350).unwrap();
        for (k, result) in [(key, Err(WorldError::Tile("timed out"))), (never, Ok(classes(never)))] {
            cover.queued.insert(k);
            cover.arrived.push((k, result));
        }
        assert_eq!((cover.failing(key), cover.last_error()), (None, None), "queued, not yet failed");

        // One pump uploads at most its pace's share; pump until both are taken.
        for frame in 1..=10 {
            if cover.uploading() == 0 {
                break;
            }
            cover.pump(gpu, frame);
        }
        assert_eq!(cover.uploading(), 0);
        assert_eq!(cover.failing(key), Some(key));
        assert_eq!(cover.failing(child), Some(key), "a deeper node wants its ancestor");
        assert_eq!(cover.failing(coarse), None, "coarser than land cover is fetched");
        assert_eq!(cover.last_error(), Some("invalid terrain tile: timed out"));
        assert_eq!(cover.failing(never), None, "resident, never failed");

        cover.insert(gpu, classes(key));
        assert_eq!(cover.failing(key), None, "resident again");
    }

    /// Gate BO1 of docs/design/m8-back-after-an-outage.md, for the ground cover.
    #[test]
    fn bo1_a_land_cover_tile_is_never_given_up() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let fetcher = Fetcher::with_loader(1, |_| Err(WorldError::Tile("never asked here")));
        let mut cover = LandCover::with(gpu, Some(fetcher), Detail::neutral(gpu));
        let key = TileKey::new(CLASS_ZOOM, 300, 700).unwrap();
        crate::never_given_up(key, |failed| {
            cover.backoff = failed;
            (cover.missing(key), cover.failing(key))
        });
    }

    fn classes(key: TileKey) -> LandCoverTile {
        LandCoverTile { key, classes: vec![10; CLASS_SIZE * CLASS_SIZE].into_boxed_slice() }
    }
}
