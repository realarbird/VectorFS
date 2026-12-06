//! The day's snow on the ground (docs/design/snow.md): a window of NOAA's daily snow analysis
//! round the aircraft, as a texture beside the view uniform (group 0, bindings 1 and 2) that the
//! passes holding snow sample at their world position ([`SNOW_MAP_WGSL`]). Snow there is the
//! larger of the map's and the weather's ([`crate::Renderer::set_snow_cover`]).

use glam::DVec3;

use crate::gpu::Gpu;
use crate::hot::Shader;

/// WGSL declaration of the snow map at group 0, bindings 1 and 2, and `snow_cover_at`. Prepend
/// it after [`crate::VIEW_WGSL`] in a pass whose group 0 is the renderer's view layout
/// ([`view_layout`]).
pub const SNOW_MAP_WGSL: Shader = crate::shader!("shaders/snow_map.wgsl");

/// A window of snow cover on the ground: `size` cells square, north up, on the tangent plane at
/// `anchor`. A point on the ground falls in the cell its east and north of the anchor put it in.
#[derive(Clone, Debug, PartialEq)]
pub struct SnowGrid {
    /// The window's centre, on the ellipsoid, ECEF metres.
    pub anchor: DVec3,
    /// Unit east at the anchor, ECEF axes.
    pub east: DVec3,
    /// Unit north at the anchor, ECEF axes.
    pub north: DVec3,
    /// Each cell's side, metres.
    pub cell_m: f64,
    /// Cells a side.
    pub size: usize,
    /// How much of each cell lies under snow, 0 (none) to 255 (all), row by row from the
    /// north-west corner.
    pub cells: Vec<u8>,
}

impl SnowGrid {
    /// Whether the window is whole: a side of 1 to `max_side` cells, as many cells as that makes,
    /// a positive cell size and a finite place.
    fn fits(&self, max_side: u32) -> bool {
        self.size > 0
            && self.size <= max_side as usize
            && self.cells.len() == self.size * self.size
            && self.cell_m.is_finite()
            && self.cell_m > 0.0
            && self.anchor.is_finite()
            && self.east.is_finite()
            && self.north.is_finite()
    }
}

/// Layout of the view bind group, group 0 of every pass the renderer draws: the view uniform
/// (binding 0), the snow map (1) and its sampler (2). Identical layouts are interchangeable, so a
/// pass can make its own.
pub fn view_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let surfaces = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("view"),
        entries: &[
            crate::atmosphere::uniform_entry(
                0,
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
            ),
            crate::atmosphere::texture_entry(1, surfaces),
            crate::atmosphere::sampler_entry(2, surfaces),
        ],
    })
}

/// Where the snow map lies, for the view uniform.
#[derive(Clone, Copy, Debug)]
struct Placement {
    anchor: DVec3,
    east: DVec3,
    north: DVec3,
    /// The window's side, metres.
    side_m: f64,
    /// Whether any cell holds snow: without, the passes skip their snow work.
    snowy: bool,
}

/// The snow map's texture and where it lies.
pub(crate) struct SnowMap {
    sampler: wgpu::Sampler,
    /// No snow anywhere, one cell: bound when there is no map, and in the shadow maps' groups.
    blank: wgpu::TextureView,
    /// The map's texture, its view and its side in cells.
    texture: Option<(wgpu::Texture, wgpu::TextureView, u32)>,
    placement: Option<Placement>,
}

impl SnowMap {
    pub fn new(gpu: &Gpu) -> Self {
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("snow map"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let blank = upload(gpu, 1, &[0]).create_view(&wgpu::TextureViewDescriptor::default());
        Self { sampler, blank, texture: None, placement: None }
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }

    pub fn blank(&self) -> &wgpu::TextureView {
        &self.blank
    }

    /// The map's view, or the blank one without a map.
    pub fn view(&self) -> &wgpu::TextureView {
        self.texture.as_ref().map_or(&self.blank, |(_, view, _)| view)
    }

    /// Puts `grid` in place of the map, or takes the map away. Returns whether the texture view
    /// changed, so the view bind group must be made again. A grid that isn't whole
    /// ([`SnowGrid::fits`]) takes the map away.
    pub fn set(&mut self, gpu: &Gpu, grid: Option<&SnowGrid>) -> bool {
        let max_side = gpu.device.limits().max_texture_dimension_2d;
        let Some(grid) = grid.filter(|grid| grid.fits(max_side)) else {
            self.placement = None;
            return self.texture.take().is_some();
        };
        self.placement = Some(Placement {
            anchor: grid.anchor,
            east: grid.east.normalize(),
            north: grid.north.normalize(),
            side_m: grid.cell_m * grid.size as f64,
            snowy: grid.cells.iter().any(|&cell| cell > 0),
        });
        let side = grid.size as u32;
        match &self.texture {
            Some((texture, _, held)) if *held == side => {
                write(gpu, texture, side, &grid.cells);
                false
            }
            _ => {
                let texture = upload(gpu, side, &grid.cells);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                self.texture = Some((texture, view, side));
                true
            }
        }
    }

    /// The view uniform's `snow_map`, `snow_east` and `snow_north` (view.wgsl's) for an eye at
    /// `eye`, ECEF metres: the eye's east and north of the window's centre, metres, the window's
    /// texture coordinates per metre and whether it holds any snow; and the window's axes. None
    /// with the eye more than a window's side from its centre, before a new one comes: a window
    /// is placed by east and north alone, so it would also show on the far side of the Earth
    /// (Antigravity's review).
    pub fn uniform(&self, eye: DVec3) -> [[f32; 4]; 3] {
        let from = self.placement.filter(|place| place.snowy).map(|place| (place, eye - place.anchor));
        let Some((place, from)) = from.filter(|(place, from)| from.length() <= place.side_m) else {
            return [[0.0; 4]; 3];
        };
        let axis = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        [
            [from.dot(place.east) as f32, from.dot(place.north) as f32, (1.0 / place.side_m) as f32, 1.0],
            axis(place.east),
            axis(place.north),
        ]
    }
}

/// The view bind group: `buffer` as the view uniform, `snow` as the snow map.
pub(crate) fn view_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
    snow: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    crate::atmosphere::bind_group(
        gpu,
        layout,
        &[
            buffer.as_entire_binding(),
            wgpu::BindingResource::TextureView(snow),
            wgpu::BindingResource::Sampler(sampler),
        ],
    )
}

/// A `side`-square single-byte texture holding `cells`.
fn upload(gpu: &Gpu, side: u32, cells: &[u8]) -> wgpu::Texture {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("snow map"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write(gpu, &texture, side, cells);
    texture
}

fn write(gpu: &Gpu, texture: &wgpu::Texture, side: u32, cells: &[u8]) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        cells,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side), rows_per_image: Some(side) },
        wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
    );
}
