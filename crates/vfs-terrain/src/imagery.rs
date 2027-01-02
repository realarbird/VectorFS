//! Satellite imagery tiles as mipmapped sRGB textures, one per Web Mercator tile. A node without
//! its own tile draws a scaled window of its nearest resident ancestor.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use vfs_render::{Gpu, Pace};
use vfs_world::error::WorldError;
use vfs_world::stream::{Backoff, Fetcher, TileSource, ancestor};
use vfs_world::tiles::TileKey;

use crate::bc7;
use crate::room::Room;

/// Esri World Imagery. Its terms for storing tiles are unconfirmed, so it stays in memory.
pub const ATTRIBUTION: &str = "Imagery: Esri, Vantor, Earthstar Geographics, and the GIS User Community";
pub const MAX_ZOOM: u8 = 18;
/// Pixels across a tile.
pub(crate) const SIZE: u32 = 256;
/// Textures kept resident, and as many more as are in use; those longest out of use go first. This many
/// where they aren't compressed: 490 MB.
const PLAIN_ROOM: usize = 1400;
/// And where they are: four times those in use, from as much memory as the plain ones get to 700 MB. A
/// flight that turns back should find the ground it saw before.
const ROOM: std::ops::RangeInclusive<usize> = 5600..=8000;
const TIMES: f32 = 4.0;
/// A tile that arrives again within this long of the last time counts as one asked for again.
const AGAIN: Duration = Duration::from_secs(60);
/// Uploads per frame at 60 frames a second, to bound the hitch when many arrive at once.
const UPLOADS_PER_FRAME: usize = 24;
/// The most uploads one pump makes however long since the last, ten frames' worth: the pump
/// paces uploads by time ([`vfs_render::allowance`]), so a software renderer's frames of seconds
/// take the hundreds that arrive meanwhile rather than 24 each.
const MAX_UPLOADS_PER_PUMP: usize = 10 * UPLOADS_PER_FRAME;

/// Where there's no picture as fine as asked for, Esri draws a gray tile that says so, unless it's asked
/// not to: then it answers 404 (docs/design/m8-imagery-gaps.md).
fn esri() -> TileSource {
    TileSource {
        name: "esri-world-imagery",
        url: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}\
              ?blankTile=false",
        max_zoom: MAX_ZOOM,
        cache: None,
        seed: None,
    }
}

/// A tile's sRGB pixels for each mip level, largest first: RGBA8, or BC7 blocks if `compressed`.
#[derive(Clone)]
pub struct Decoded {
    levels: Vec<Vec<u8>>,
    compressed: bool,
}

impl Decoded {
    fn new(pixels: Vec<u8>, compressed: bool) -> Self {
        let mut levels = mip_chain(pixels);
        if compressed {
            for (level, pixels) in levels.iter_mut().enumerate() {
                *pixels = bc7::compress(pixels, SIZE as usize >> level);
            }
        }
        Self { levels, compressed }
    }
}

fn decode(bytes: &[u8], compressed: bool) -> Result<Decoded, WorldError> {
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGBA);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(
        zune_jpeg::zune_core::bytestream::ZCursor::new(bytes),
        options,
    );
    let pixels = decoder.decode().map_err(|e| WorldError::Fetch(format!("imagery decode: {e:?}")))?;
    let (width, height) = decoder.dimensions().ok_or(WorldError::Tile("imagery without dimensions"))?;
    if (width, height) != (SIZE as usize, SIZE as usize) || pixels.len() != width * height * 4 {
        return Err(WorldError::Tile("imagery tile is not 256 by 256"));
    }
    Ok(Decoded::new(pixels, compressed))
}

fn srgb_to_linear() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })
    })
}

fn linear_to_srgb(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Box-filtered mips, averaged in linear light so distant ground does not darken.
fn mip_chain(base: Vec<u8>) -> Vec<Vec<u8>> {
    let table = srgb_to_linear();
    let mut levels = vec![base];
    let mut size = SIZE as usize;
    while size > 1 {
        let half = size / 2;
        let source = levels.last().map(Vec::as_slice).unwrap_or_default();
        let mut next = vec![0_u8; half * half * 4];
        for y in 0..half {
            for x in 0..half {
                for channel in 0..4 {
                    let texel =
                        |dx: usize, dy: usize| source[((2 * y + dy) * size + 2 * x + dx) * 4 + channel];
                    let out = &mut next[(y * half + x) * 4 + channel];
                    if channel == 3 {
                        let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .iter()
                            .map(|&(dx, dy)| u32::from(texel(dx, dy)))
                            .sum();
                        *out = (sum / 4) as u8;
                    } else {
                        let sum: f32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .iter()
                            .map(|&(dx, dy)| table[texel(dx, dy) as usize])
                            .sum();
                        *out = linear_to_srgb(sum * 0.25);
                    }
                }
            }
        }
        levels.push(next);
        size = half;
    }
    levels
}

struct Resident {
    group: wgpu::BindGroup,
    last_used: u64,
}

/// Tiles that were let go and arrived again soon after. They aren't stored, so each was one more
/// request: this went unseen at a full screen until 28 December 2026 (docs/design/m8-ground-pictures.md).
struct Again {
    /// When each arrived last. What's older than [`AGAIN`] goes with each count.
    arrived: HashMap<TileKey, Instant>,
    count: usize,
    since: Instant,
}

impl Again {
    fn new(now: Instant) -> Self {
        Self { arrived: HashMap::new(), count: 0, since: now }
    }

    fn arrived(&mut self, key: TileKey, now: Instant) {
        let last = self.arrived.insert(key, now);
        self.count += usize::from(last.is_some_and(|last| now - last < AGAIN));
    }

    /// Once in [`AGAIN`], how many arrived again since the last time it told, if any did.
    fn tell(&mut self, now: Instant) -> Option<usize> {
        if now - self.since < AGAIN {
            return None;
        }
        self.since = now;
        self.arrived.retain(|_, last| now - *last < AGAIN);
        Some(std::mem::take(&mut self.count)).filter(|count| *count > 0)
    }
}

pub struct Imagery {
    /// None in tests, which draw only the neutral ground.
    fetcher: Option<Fetcher<Decoded>>,
    /// Decoded tiles waiting for their turn to upload, at most one per tile.
    arrived: Vec<(TileKey, Result<Decoded, WorldError>)>,
    /// The tiles in `arrived`, which are not asked for again while they wait.
    queued: HashSet<TileKey>,
    textures: HashMap<TileKey, Resident>,
    /// The tiles there's no picture for. The ground under one wants the next coarser.
    absent: HashSet<TileKey>,
    backoff: Backoff,
    /// The last failure's text (m8-data-status.md).
    last_error: Option<String>,
    /// Paces uploads by the time between pumps.
    pace: Pace,
    room: Room,
    /// Textures used since the last pump.
    used: usize,
    again: Again,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Shown before any imagery has arrived: a muted mid-latitude ground colour.
    pub neutral: wgpu::BindGroup,
}

impl Imagery {
    pub fn new(gpu: &Gpu) -> Self {
        Self::fetching(gpu, gpu.device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC))
    }

    fn fetching(gpu: &Gpu, compressed: bool) -> Self {
        if !compressed {
            log::info!("imagery: this GPU can't read compressed pictures, so the ground's stay plain");
        }
        let limits = if compressed { ROOM } else { PLAIN_ROOM..=PLAIN_ROOM };
        Self::with(gpu, Some(Fetcher::new(esri(), 6, move |_, bytes| decode(bytes, compressed))), limits)
    }

    /// Imagery that never fetches a tile: every node draws the neutral ground.
    #[cfg(test)]
    pub(crate) fn offline(gpu: &Gpu) -> Self {
        Self::with(gpu, None, PLAIN_ROOM..=PLAIN_ROOM)
    }

    /// Imagery that makes up its own tiles, notes each one `asked` for, and holds `room` of them
    /// besides those in use.
    #[cfg(test)]
    pub(crate) fn made_up(
        gpu: &Gpu,
        room: usize,
        asked: std::sync::Arc<std::sync::Mutex<Vec<TileKey>>>,
    ) -> Self {
        let tile = Decoded::new(vec![128; (SIZE * SIZE * 4) as usize], false);
        let load = move |key| {
            asked.lock().unwrap().push(key);
            Ok(tile.clone())
        };
        Self::with(gpu, Some(Fetcher::with_loader(6, load)), room..=room)
    }

    /// Offline imagery whose neutral ground is `rgba` (sRGB), as if every node's photo were it.
    #[cfg(test)]
    pub(crate) fn offline_coloured(gpu: &Gpu, rgba: [u8; 4]) -> Self {
        let mut imagery = Self::offline(gpu);
        let texture = create_texture(gpu, 1, &plain(rgba));
        imagery.neutral = group(gpu, &imagery.layout, &imagery.sampler, &texture);
        imagery
    }

    fn with(gpu: &Gpu, fetcher: Option<Fetcher<Decoded>>, limits: std::ops::RangeInclusive<usize>) -> Self {
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain imagery"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fragment,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain imagery"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let neutral_texture = create_texture(gpu, 1, &plain([92, 96, 78, 255]));
        let neutral = group(gpu, &layout, &sampler, &neutral_texture);
        Self {
            fetcher,
            arrived: Vec::new(),
            queued: HashSet::new(),
            textures: HashMap::new(),
            absent: HashSet::new(),
            backoff: Backoff::default(),
            last_error: None,
            pace: Pace::default(),
            room: Room::new(TIMES, limits, Instant::now()),
            used: 0,
            again: Again::new(Instant::now()),
            layout,
            sampler,
            neutral,
        }
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The tile a node should draw imagery from, with `[scale, scale, offset_u, offset_v]` mapping
    /// the node's own 0..1 texture coordinates into that tile.
    pub fn best(&self, key: TileKey) -> Option<(TileKey, [f32; 4])> {
        (0..=key.z.min(MAX_ZOOM)).rev().map(|z| ancestor(key, z)).find(|a| self.textures.contains_key(a)).map(
            |source| {
                let depth = key.z - source.z;
                let scale = 1.0 / f64::from(1_u32 << depth);
                let u = f64::from(key.x - (source.x << depth)) * scale;
                let v = f64::from(key.y - (source.y << depth)) * scale;
                (source, [scale as f32, scale as f32, u as f32, v as f32])
            },
        )
    }

    pub fn group(&self, key: TileKey) -> Option<&wgpu::BindGroup> {
        self.textures.get(&key).map(|r| &r.group)
    }

    pub fn touch(&mut self, key: TileKey, frame: u64) {
        if let Some(resident) = self.textures.get_mut(&key)
            && resident.last_used != frame
        {
            resident.last_used = frame;
            self.used += 1;
        }
    }

    /// Keeps the tile a node at `key` would like, if it's resident. A node wants it whether or not it's
    /// built yet: one that came first would otherwise go again, and be asked for again.
    pub fn keep_wanted(&mut self, key: TileKey, frame: u64) {
        self.touch(self.finest(key), frame);
    }

    /// The finest imagery tile there is for a node at `key`, as far as is known.
    fn finest(&self, key: TileKey) -> TileKey {
        let mut finest = ancestor(key, MAX_ZOOM);
        while finest.z > 0 && self.absent.contains(&finest) {
            finest = ancestor(finest, finest.z - 1);
        }
        finest
    }

    /// The imagery tile a node at `key` would like, if it is neither resident nor waiting to
    /// upload, and may be asked for.
    pub fn missing(&self, key: TileKey) -> Option<TileKey> {
        let wanted = self.finest(key);
        (!self.textures.contains_key(&wanted)
            && !self.queued.contains(&wanted)
            && self.backoff.may_ask(wanted))
        .then_some(wanted)
    }

    /// The imagery tile a node at `key` would like, if it failed since it last succeeded and isn't
    /// resident: missing data, whether or not its retry is due (m8-data-status.md).
    pub fn failing(&self, key: TileKey) -> Option<TileKey> {
        let wanted = self.finest(key);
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

    /// Decoded tiles still queued for upload.
    pub fn uploading(&self) -> usize {
        self.arrived.len()
    }

    /// Queues tiles the fetcher finished, once each. A tile resident or already queued is dropped:
    /// it was asked for again before its first copy arrived or uploaded. A copy that decoded takes
    /// the place of a queued failure, which would otherwise send the tile into backoff.
    fn receive(&mut self, results: Vec<(TileKey, Result<Decoded, WorldError>)>) {
        for (key, result) in results {
            if self.textures.contains_key(&key) {
                continue;
            }
            if self.queued.insert(key) {
                self.arrived.push((key, result));
            } else if result.is_ok()
                && let Some(queued) = self.arrived.iter_mut().find(|(k, r)| *k == key && r.is_err())
            {
                queued.1 = result;
            }
        }
    }

    pub fn pump(&mut self, gpu: &Gpu, frame: u64) {
        let now = Instant::now();
        let results = self.fetcher.as_ref().map(Fetcher::poll).unwrap_or_default();
        self.receive(results);
        let count = self.arrived.len().min(self.pace.next(UPLOADS_PER_FRAME, MAX_UPLOADS_PER_PUMP));
        for (key, result) in self.arrived.drain(..count) {
            self.queued.remove(&key);
            match result {
                Ok(decoded) => {
                    let texture = create_texture(gpu, SIZE, &decoded);
                    let group = group(gpu, &self.layout, &self.sampler, &texture);
                    self.textures.insert(key, Resident { group, last_used: frame });
                    self.again.arrived(key, now);
                    self.backoff.succeeded(key);
                }
                Err(WorldError::NoSuchTile) if key.z > 0 => {
                    log::debug!("imagery {}: no picture this fine", key.name());
                    self.absent.insert(key);
                    self.backoff.succeeded(key);
                }
                Err(error) => {
                    log::debug!("imagery {} failed: {error}", key.name());
                    self.last_error = Some(error.to_string());
                    self.backoff.failed(key);
                }
            }
        }
        if let Some(count) = self.again.tell(now) {
            log::info!(
                "imagery: {count} of the ground's pictures were let go and asked for again within a minute; \
                 {} are held",
                self.textures.len()
            );
        }
        let room = self.room.next(std::mem::take(&mut self.used), now);
        if self.textures.len() > room {
            let mut ages: Vec<(u64, TileKey)> =
                self.textures.iter().filter(|(k, _)| k.z > 2).map(|(k, r)| (r.last_used, *k)).collect();
            ages.sort_unstable();
            for (last_used, key) in ages.into_iter().take(self.textures.len() - room) {
                if last_used + 2 < frame {
                    self.textures.remove(&key);
                }
            }
        }
    }
}

/// One dot of one color.
fn plain(rgba: [u8; 4]) -> Decoded {
    Decoded { levels: vec![rgba.to_vec()], compressed: false }
}

fn create_texture(gpu: &Gpu, size: u32, tile: &Decoded) -> wgpu::Texture {
    let format = if tile.compressed {
        wgpu::TextureFormat::Bc7RgbaUnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8UnormSrgb
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain imagery"),
        size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
        mip_level_count: tile.levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, pixels) in tile.levels.iter().enumerate() {
        let side = (size >> level).max(1);
        // The smallest levels are smaller than a block and take a whole one.
        let (side, row) = if tile.compressed {
            (side.next_multiple_of(4), side.div_ceil(4) * 16)
        } else {
            (side, side * 4)
        };
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(side) },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        );
    }
    texture
}

fn group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    texture: &wgpu::Texture,
) -> wgpu::BindGroup {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain imagery"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile() -> Result<Decoded, WorldError> {
        Ok(Decoded::new(vec![128; (SIZE * SIZE * 4) as usize], false))
    }

    /// At a low frame rate tiles arrive faster than they upload. A tile waiting to upload must not
    /// be asked for again, nor queued twice, or the queue grows without bound.
    #[test]
    fn a_tile_waiting_to_upload_is_neither_asked_for_again_nor_queued_twice() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let mut imagery = Imagery::new(gpu);
        let key = TileKey::new(MAX_ZOOM, 49_000, 95_000).unwrap();
        let other = TileKey::new(MAX_ZOOM, 49_001, 95_000).unwrap();
        assert_eq!(imagery.missing(key), Some(key));

        imagery.receive(vec![(key, tile()), (key, tile()), (other, tile())]);
        assert_eq!(imagery.uploading(), 2);
        assert_eq!(imagery.missing(key), None);
        // A copy that was in flight when the first arrived.
        imagery.receive(vec![(key, tile())]);
        assert_eq!(imagery.uploading(), 2);

        imagery.pump(gpu, 1);
        assert_eq!(imagery.uploading(), 0);
        assert!(imagery.group(key).is_some() && imagery.group(other).is_some());
        assert_eq!(imagery.missing(key), None);
        // And one arriving once it is resident.
        imagery.receive(vec![(key, tile())]);
        assert_eq!(imagery.uploading(), 0);

        // A copy that decoded replaces a queued failure, so the tile uploads instead of backing off.
        let third = TileKey::new(MAX_ZOOM, 49_002, 95_000).unwrap();
        imagery.receive(vec![(third, Err(WorldError::Tile("timed out")))]);
        imagery.receive(vec![(third, tile()), (third, Err(WorldError::Tile("timed out")))]);
        assert_eq!(imagery.uploading(), 1);
        imagery.pump(gpu, 2);
        assert!(imagery.group(third).is_some());
    }

    /// m8-data-status.md, gate 1: a tile is failing from a failed result to a resident copy, and
    /// a tile that never failed isn't, while it waits to upload or to arrive.
    #[test]
    fn a_tile_is_failing_from_a_failure_until_a_copy_is_resident() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let mut imagery = Imagery::offline(gpu);
        let key = TileKey::new(MAX_ZOOM, 49_000, 95_000).unwrap();
        let other = TileKey::new(MAX_ZOOM, 49_001, 95_000).unwrap();
        let child = TileKey::new(MAX_ZOOM + 1, 98_000, 190_000).unwrap();
        assert_eq!((imagery.failing(key), imagery.last_error()), (None, None));

        imagery.receive(vec![(key, Err(WorldError::Tile("timed out"))), (other, tile())]);
        assert_eq!(imagery.failing(key), None, "queued, not yet failed");
        imagery.pump(gpu, 1);
        assert_eq!(imagery.failing(key), Some(key));
        assert_eq!(imagery.failing(child), Some(key), "a deeper node wants its ancestor");
        assert_eq!(imagery.last_error(), Some("invalid terrain tile: timed out"));
        assert_eq!(imagery.failing(other), None, "resident");

        let never = TileKey::new(MAX_ZOOM, 49_002, 95_000).unwrap();
        imagery.receive(vec![(never, tile())]);
        assert_eq!(imagery.failing(never), None, "queued, never failed");

        imagery.receive(vec![(key, tile())]);
        imagery.pump(gpu, 2);
        assert!(imagery.group(key).is_some());
        assert_eq!(imagery.failing(key), None, "resident again");
    }

    /// A tile some node wants stays though there's no room, however long the node takes to be built, and so
    /// does the coarser one that stands for a picture there isn't. One that nobody wants goes.
    #[test]
    fn a_wanted_picture_stays_and_an_unwanted_one_goes() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let mut imagery = Imagery::with(gpu, None, 0..=0);
        let [near, bare, unwanted] =
            [49_000, 49_010, 49_020].map(|x| TileKey::new(MAX_ZOOM, x, 95_000).unwrap());
        let deeper = TileKey::new(MAX_ZOOM + 1, 2 * near.x + 1, 2 * near.y).unwrap();
        let coarser = ancestor(bare, MAX_ZOOM - 1);
        imagery.receive(vec![(bare, Err(WorldError::NoSuchTile))]);
        imagery.pump(gpu, 1);
        imagery.receive(vec![(near, tile()), (coarser, tile()), (unwanted, tile())]);
        for frame in 2..12 {
            imagery.pump(gpu, frame);
            for node in [deeper, bare] {
                imagery.keep_wanted(node, frame);
            }
        }
        assert!(imagery.group(near).is_some() && imagery.group(coarser).is_some());
        assert!(imagery.group(unwanted).is_none());
        for frame in 12..16 {
            imagery.pump(gpu, frame);
        }
        assert!(imagery.group(near).is_none(), "once no node wants it, it goes too");
    }

    /// Four in use make room for sixteen: of eighteen the two longest out of use go.
    #[test]
    fn there_is_room_for_four_times_the_pictures_in_use() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let mut imagery = Imagery::with(gpu, None, 2..=100);
        let keys: Vec<_> = (0..18).map(|x| TileKey::new(MAX_ZOOM, 49_000 + x, 95_000).unwrap()).collect();
        imagery.receive(keys.iter().map(|&key| (key, tile())).collect());
        for frame in 1..12 {
            imagery.pump(gpu, frame);
            // All of them at first, then the first four.
            for &key in &keys[..if frame < 3 { 18 } else { 4 }] {
                imagery.keep_wanted(key, frame);
                imagery.touch(key, frame);
            }
            if frame == 6 {
                assert_eq!(imagery.textures.len(), 18, "the room comes down slowly");
                imagery.room = Room::new(TIMES, 2..=100, Instant::now());
            }
        }
        assert_eq!(imagery.textures.len(), 16);
        assert!(keys[..4].iter().all(|key| imagery.group(*key).is_some()));
    }

    /// Gate GP10: where the GPU can't read compressed pictures they're what they were.
    #[test]
    fn a_gpu_that_cannot_read_compressed_pictures_gets_plain_ones() {
        let pixels = bc7::tests::ground(SIZE as usize);
        let [plain, compressed] = [false, true].map(|can| Decoded::new(pixels.clone(), can));
        assert_eq!(plain.levels, mip_chain(pixels));
        let sizes = |tile: &Decoded| tile.levels.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(sizes(&plain), [262_144, 65_536, 16_384, 4_096, 1_024, 256, 64, 16, 4]);
        assert_eq!(sizes(&compressed), [65_536, 16_384, 4_096, 1_024, 256, 64, 16, 16, 16]);
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let limits = |can| Imagery::fetching(capture.gpu(), can).room.limits();
        assert_eq!([limits(false), limits(true)], [1400..=1400, 5600..=8000]);
        // And the device is asked.
        let can = capture.gpu().device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        assert_eq!(Imagery::new(capture.gpu()).room.limits(), limits(can));
    }

    /// Every level of a tile as the GPU reads it, against our own reading of its blocks: the right rows,
    /// the right order, and the smallest levels too.
    #[test]
    fn the_gpu_reads_a_compressed_tile_as_it_was_written() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let bc = wgpu::Features::TEXTURE_COMPRESSION_BC;
        if !gpu.adapter.features().contains(bc) {
            return;
        }
        assert!(gpu.device.features().contains(bc), "the device was asked for it");
        for compressed in [true, false] {
            let tile = Decoded::new(bc7::tests::ground(SIZE as usize), compressed);
            let texture = create_texture(gpu, SIZE, &tile);
            assert_eq!(texture.mip_level_count(), 9);
            for (level, bytes) in tile.levels.iter().enumerate() {
                let side = SIZE as usize >> level;
                let written = if compressed { bc7::tests::decompress(bytes, side) } else { bytes.clone() };
                let read = texels(gpu, &texture, level as u32);
                assert_eq!(read.len(), written.len());
                let most = read.iter().zip(&written).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(most <= Some(1), "level {level} is {most:?} off, compressed: {compressed}");
            }
        }
    }

    /// One level of a texture as a shader loads it, in sRGB.
    fn texels(gpu: &Gpu, texture: &wgpu::Texture, level: u32) -> Vec<u8> {
        let side = u64::from(texture.width() >> level);
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var tile: texture_2d<f32>;
                 @group(0) @binding(1) var<storage, read_write> out: array<vec4f>;
                 @compute @workgroup_size(1) fn main(@builtin(global_invocation_id) at: vec3u) {
                     out[at.y * textureDimensions(tile).x + at.x] = textureLoad(tile, at.xy, 0);
                 }"
                .into(),
            ),
        });
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: side * side * 16,
                usage,
                mapped_at_creation: false,
            })
        };
        let out = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let copy = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: level,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
            ],
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(side as u32, side as u32, 1);
        }
        encoder.copy_buffer_to_buffer(&out, 0, &copy, 0, side * side * 16);
        gpu.queue.submit([encoder.finish()]);
        copy.slice(..).map_async(wgpu::MapMode::Read, |mapped| mapped.unwrap());
        gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = copy.slice(..).get_mapped_range().unwrap();
        let linear: Vec<f32> = bytes.chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let srgb =
            |(i, v): (usize, &f32)| if i % 4 == 3 { (v * 255.0).round() as u8 } else { linear_to_srgb(*v) };
        linear.iter().enumerate().map(srgb).collect()
    }

    #[test]
    fn pictures_that_arrive_again_are_told_once_a_minute() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let [a, b] = [1, 2].map(|x| TileKey::new(MAX_ZOOM, x, 0).unwrap());
        let mut again = Again::new(start);
        for (key, seconds) in [(a, 1), (b, 2), (a, 10), (a, 20)] {
            again.arrived(key, at(seconds));
            assert_eq!(again.tell(at(seconds)), None);
        }
        assert_eq!(again.tell(at(60)), Some(2));
        assert_eq!(again.tell(at(61)), None, "not in every frame");
        // One that comes back after more than a minute is what a flight does.
        again.arrived(b, at(63));
        assert_eq!(again.tell(at(120)), None);
        again.arrived(b, at(121));
        assert_eq!(again.tell(at(180)), Some(1));
        assert_eq!(again.tell(at(300)), None);
        assert!(again.arrived.is_empty(), "and nothing is remembered for longer");
    }

    /// Fetches what the nodes at `keys` want from `load`, as the terrain does each frame, until
    /// there's nothing more to ask for. The tiles asked for, in the order they were.
    fn settle(
        gpu: &Gpu,
        keys: &[TileKey],
        load: impl Fn(TileKey) -> Result<Decoded, WorldError> + Send + Sync + 'static,
    ) -> (Imagery, Vec<TileKey>) {
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&asked);
        let fetcher = Fetcher::with_loader(1, move |key| {
            log.lock().unwrap().push(key);
            load(key)
        });
        let mut imagery = Imagery::with(gpu, Some(fetcher), ROOM);
        for frame in 0..5_000 {
            imagery.pump(gpu, frame);
            let wanted: Vec<_> = keys.iter().filter_map(|&key| Some((imagery.missing(key)?, 1.0))).collect();
            if wanted.is_empty() && imagery.uploading() == 0 {
                break;
            }
            imagery.want(wanted);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let asked = asked.lock().unwrap().clone();
        (imagery, asked)
    }

    /// m8-imagery-gaps.md, gates 2 and 4: where there's no picture as fine as a node would like, the
    /// next coarser is asked for and drawn, each once. Elsewhere the finest is, and nothing else.
    #[test]
    fn the_ground_without_a_close_up_picture_wants_the_next_coarser_once() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        // The four tiles of one parent, and a deeper node in the first of them.
        let parent = TileKey::new(MAX_ZOOM - 1, 24_500, 47_500).unwrap();
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .map(|(x, y)| TileKey::new(MAX_ZOOM, 2 * parent.x + x, 2 * parent.y + y).unwrap());
        let deeper = TileKey::new(MAX_ZOOM + 1, 2 * four[0].x, 2 * four[0].y).unwrap();
        let nodes = [four.as_slice(), &[deeper]].concat();
        for finest in [MAX_ZOOM, MAX_ZOOM - 1, MAX_ZOOM - 2] {
            let (imagery, mut asked) = settle(capture.gpu(), &nodes, move |key| {
                if key.z > finest { Err(WorldError::NoSuchTile) } else { tile() }
            });
            let mut expected = four.to_vec();
            expected.extend((finest..MAX_ZOOM).rev().map(|z| ancestor(parent, z)));
            asked.sort_unstable();
            expected.sort_unstable();
            assert_eq!(asked, expected, "zoom {finest}");
            for node in nodes.iter().copied() {
                let (drawn, _) = imagery.best(node).unwrap();
                assert_eq!(drawn, ancestor(node, finest));
                assert_eq!((imagery.missing(node), imagery.failing(node)), (None, None), "zoom {finest}");
            }
            assert_eq!(imagery.last_error(), None);
        }
    }

    /// Gate 3: any other failure is the server's or the network's, so the same tile is wanted still,
    /// after its wait, and counts as failing.
    #[test]
    fn a_picture_that_fails_to_come_is_still_wanted() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let gpu = capture.gpu();
        let key = TileKey::new(MAX_ZOOM, 49_000, 95_000).unwrap();
        for text in ["http status: 500", "timeout: global", "imagery decode"] {
            let (mut imagery, asked) = settle(gpu, &[key], move |_| Err(WorldError::Fetch(text.to_owned())));
            assert_eq!(asked, [key], "{text}: its wait isn't over");
            assert_eq!((imagery.missing(key), imagery.failing(key)), (None, Some(key)), "{text}");
            assert!(imagery.last_error().is_some_and(|error| error.contains(text)));
            imagery.receive(vec![(key, tile())]);
            imagery.pump(gpu, 9_000);
            assert_eq!(imagery.best(key).unwrap().0, key);
        }
    }

    /// Gate BO1 of docs/design/m8-back-after-an-outage.md: however often a picture has failed, it's
    /// asked for again once its wait is over, which is never more than 120 s.
    #[test]
    fn bo1_a_picture_is_never_given_up() {
        let Some(capture) = vfs_render::Capture::for_test(8, 8) else { return };
        let mut imagery = Imagery::new(capture.gpu());
        let key = TileKey::new(MAX_ZOOM, 49_000, 95_000).unwrap();
        crate::never_given_up(key, |failed| {
            imagery.backoff = failed;
            (imagery.missing(key), imagery.failing(key))
        });
    }

    /// The map server's own option, without which it draws its gray tile.
    #[test]
    fn esri_is_asked_not_to_draw_a_tile_it_hasnt_got() {
        assert!(esri().url.ends_with("/tile/{z}/{y}/{x}?blankTile=false"), "{}", esri().url);
    }
}
