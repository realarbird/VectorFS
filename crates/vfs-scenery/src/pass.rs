use crate::*;
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec4};
use std::{collections::BTreeMap, num::NonZeroU64, sync::Arc};
use vfs_render::{
    FOG_WGSL, FrameView, GeometryPass, Gpu, Hot, LAMP_POOLS_WGSL, Pace, Reloads, SHADOW_FORMAT,
    SNOW_MAP_WGSL, Shader, ShadowTarget, Uplight, VIEW_WGSL, decal_depth_state, decal_target, depth_state,
    gbuffer_targets, lamp_pipelines, lamp_pool_constants, transparent_depth_state, transparent_target,
    wet_decal_targets,
};
use vfs_world::{
    tiles::TileKey,
    vector::{FAR_SEA_ZOOM, VectorTile},
};
const SHADER: Shader = vfs_render::shader!("scenery.wgsl");
/// Every building, bridge and pier casts into sun cascades whose texels are at most
/// `FULL_SHADOW_TEXEL_M` (the nearest cascade `c0`, ~1.2 m a texel). In coarser cascades up to
/// `SHADOW_TEXEL_M` (`c1`, ~7 m a texel, where the resolve lifts receivers by `1.5 * texel` ≈ 11 m
/// along their normal), only tall buildings and large tall landmarks (`0..low_first`) cast, keeping
/// the skyline's shadows while dropping the low houses that cannot shadow flat ground there. In
/// coarser cascades still (`c2`, ~23 m a texel) no building casts.
const FULL_SHADOW_TEXEL_M: f32 = TREE_SHADOW_TEXEL_M;
const SHADOW_TEXEL_M: f32 = 10.0;
/// Water's ripples are one pattern on a plane tangent at a point near the eye, so they run on
/// across tile seams. The point moves, and the pattern jumps, only once the eye is this far from
/// it: the scenery region reaches some 8 km from its airport, so its water is out of sight by then.
const RIPPLE_FRAME_REACH_M: f64 = 50_000.0;
/// Finished tiles uploaded a frame at 60 frames a second, and at most in one frame however long
/// since the last: uploads are paced by time ([`vfs_render::allowance`]), so a software
/// renderer's frames of seconds take the tiles that were meshed meanwhile, not one each.
const TILE_UPLOADS_PER_FRAME: usize = 1;
pub(crate) const MAX_TILE_UPLOADS: usize = 8;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Draw {
    /// The tile's centre, eye-relative.
    origin: [f32; 4],
    /// xyz: the ripple plane's east and north in ECEF axes; w: the tile centre's east and north
    /// on it, metres.
    east: [f32; 4],
    north: [f32; 4],
    /// xyz: the plane's up, which tells walls from roofs; w: the tile centre's height along it,
    /// metres.
    up: [f32; 4],
    /// xyz: the tile centre's own up, for its streetlamps, its buildings' storeys and its roads;
    /// w: radians of the view to a pixel.
    lamp: [f32; 4],
    /// x: day of year (0 to 365, Jan 1 = 0); y: tile centre's latitude, degrees (-90 to 90);
    /// z: tile centre's height above sea level, metres; w: unused.
    season: [f32; 4],
}
/// The plane water's ripples are laid out on: tangent at `origin`, with its east and north.
#[derive(Clone, Copy)]
struct RippleFrame {
    origin: DVec3,
    east: DVec3,
    north: DVec3,
    up: DVec3,
}
impl RippleFrame {
    fn at(origin: DVec3) -> Self {
        let up = origin.normalize_or(DVec3::Z);
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        Self { origin, east, north: up.cross(east), up }
    }
    /// The plane's east, north and up in ECEF axes for a tile centred at `centre`, each with the
    /// centre's place along it: the shader adds a vertex's tile-relative position along each.
    fn axes(&self, centre: DVec3) -> [[f32; 4]; 3] {
        let offset = centre - self.origin;
        [self.east, self.north, self.up].map(|a| a.as_vec3().extend(offset.dot(a) as f32).to_array())
    }
}
/// Buildings and water from one module: the same shader, water with a depth bias so it stays over
/// the terrain's drape of the same ground, and buildings again into the sun's cascades. The
/// streetlamps' fixtures and the pools of their light, over the lit frame.
struct Pipelines {
    buildings: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    lamps: wgpu::RenderPipeline,
    light: wgpu::RenderPipeline,
    trees: wgpu::RenderPipeline,
    /// Depth-only tree shadow pipeline (no fragment stage, early-Z preserved) for conifers and
    /// full-leaf broadleaves.
    tree_shadow: wgpu::RenderPipeline,
    /// Discarding tree shadow pipeline for broadleaf draws on tiles where crowns can thin.
    tree_shadow_thin: wgpu::RenderPipeline,
    roads: wgpu::RenderPipeline,
    wet_roads: wgpu::RenderPipeline,
    traffic: wgpu::RenderPipeline,
}
/// Traffic at night (scenery.wgsl's `vs_traffic`): residential streets' from tiles reaching within
/// the roads' range, main roads' from those within `TRAFFIC_RANGE_M`. Each segment draws
/// `TRAFFIC_CARS` cars each way, a headlight and a taillight each, six vertices a light.
const TRAFFIC_RANGE_M: f64 = 8000.0;
const TRAFFIC_VERTICES: u32 = 2 * 3 * 2 * 6;
/// Roads are laid from tiles reaching within this of the eye: where their decals have faded out
/// (scenery.wgsl's ROAD_FADE_M).
const ROAD_RANGE_M: f64 = 2500.0;
/// A road segment's box (roads.rs): its corners, bit 0 its end, bit 1 its side, bit 2 above or
/// below its line, each face wound outward.
const ROAD_BOX: [u16; 36] = [
    0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7,
    6,
];
/// Trees are drawn from tiles reaching within this of the eye (scenery.wgsl's TREE_RANGE_M), and
/// in their detailed shapes from those within `TREE_DETAIL_M`.
const TREE_RANGE_M: f64 = 4000.0;
const TREE_DETAIL_M: f64 = 1500.0;
/// Trees cast into the sun's cascades whose texels are at most this, metres: a crown's shadow
/// in a coarser one is a texel or less, and casting into every cascade cost the most of all
/// their drawing (the measurement in tests.rs). The nearest cascade, as far as their detail.
const TREE_SHADOW_TEXEL_M: f32 = 2.0;
struct Resident {
    tile: Arc<VectorTile>,
    /// How much of the tile was built (mesh.rs's `Detail`).
    detail: Detail,
    buffer: wgpu::Buffer,
    /// The tile's u16 indices, and each chunk's first index and first vertex (`BuildingIndices`).
    index: Option<(wgpu::Buffer, Vec<(u32, u32)>)>,
    count: u32,
    /// Elements before this are tall buildings (cast into coarser cascades too); from it to
    /// `water_first` are lower buildings, bridges and piers.
    low_first: u32,
    /// Elements from here on are water.
    water_first: u32,
    /// The tile's streetlamps, one instance each.
    lamps: Option<(wgpu::Buffer, u32)>,
    /// The light they send up, onto a cloud layer's base.
    uplight: Arc<[Uplight]>,
    /// The tile's trees, one instance each, conifers first: the buffer, how many conifers, how
    /// many in all.
    trees: Option<(wgpu::Buffer, u32, u32)>,
    /// Min and max MSL of broadleaf trees in this tile, metres, or `None` if it has no broadleaves.
    broadleaf_msl: Option<(f32, f32)>,
    /// Whether any broadleaf on this tile can have crown density under 1 on the current day.
    broadleaves_thin: bool,
    /// Whether its trees are far enough to draw in their simple shapes, as of this frame.
    trees_far: bool,
    /// The tile's road segments, one instance each, paths first, and the ranges of them carrying
    /// traffic: residential streets', then main roads'.
    roads: Option<(wgpu::Buffer, u32)>,
    traffic: [std::ops::Range<u32>; 2],
    /// Which upload of a mesh this is, so a tile meshed again is told from the one before.
    upload: u64,
    /// The ellipsoid's normal at the tile's centre, the way its streetlamps stand.
    zenith: glam::Vec3,
    /// Latitude of the tile's centre, degrees (-90 to 90), for seasonal tree phenology.
    lat_deg: f32,
    /// Height of `centre` above mean sea level, metres, for per-tree elevation in the shader.
    centre_msl: f32,
    centre: DVec3,
    bounds: (DVec3, f64),
    bytes: usize,
    buildings: usize,
}
struct Deferred {
    tile: Arc<VectorTile>,
    centre: DVec3,
    bytes: usize,
    requested: bool,
}
pub struct Buildings {
    link: Arc<SceneryLink>,
    pipelines: Hot<Pipelines>,
    draw_buffer: wgpu::Buffer,
    draw_group: wgpu::BindGroup,
    stride: u64,
    resident: BTreeMap<TileKey, Resident>,
    /// Tiles the camera sees, each with its slot in the origins buffer.
    draws: Vec<(TileKey, u32)>,
    /// Of those, the ones with trees near enough to draw, and with roads.
    tree_draws: Vec<(TileKey, u32)>,
    road_draws: Vec<(TileKey, u32)>,
    /// Tiles whose traffic shows, with their slots and whether their residential streets' does,
    /// at night only.
    traffic_draws: Vec<(TileKey, u32, bool)>,
    /// The road segments' box indices, and whether roads are laid (tests leave them out).
    road_box: wgpu::Buffer,
    roads: bool,
    traffic: bool,
    /// Tiles whose trees cast into each of the sun's cascades, with their slots.
    tree_casters: [Vec<(TileKey, u32)>; 3],
    /// The tree shapes' vertices and indices (trees.rs), and where each shape lies in them.
    tree_shapes: (wgpu::Buffer, wgpu::Buffer, TreeShapes),
    /// Tiles with buildings that cast into each of the sun's cascades, with their slots.
    casters: [Vec<(TileKey, u32)>; 3],
    /// Whether each sun cascade draws only tall buildings (`0..low_first`) instead of all
    /// buildings (`0..water_first`).
    caster_tall_only: [bool; 3],
    ripples: Option<RippleFrame>,
    deferred: BTreeMap<TileKey, Deferred>,
    budget: usize,
    evictions: u64,
    serial: u64,
    error: Option<String>,
    /// Meshes uploaded so far.
    uploads: u64,
    /// Paces uploads by the time between frames.
    pace: Pace,
    /// Every resident tile's streetlamps' light going up, with its serial, and the tiles and
    /// uploads it was gathered from.
    uplight: (u64, Arc<[Uplight]>),
    uplight_from: Vec<(TileKey, u64)>,
}
impl Buildings {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout, link: Arc<SceneryLink>) -> Self {
        let d = &gpu.device;
        // Each tile's draw uniform at an offset the device can bind.
        let align = u64::from(d.limits().min_uniform_buffer_offset_alignment).max(16);
        let stride = (size_of::<Draw>() as u64).div_ceil(align) * align;
        let draw_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scenery draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                // The fragment stage reads the ripple plane's axes.
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(size_of::<Draw>() as u64),
                },
                count: None,
            }],
        });
        let draw_buffer = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scenery origins"),
            size: stride * MAX_TILES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scenery origins"),
            layout: &draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_buffer,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<Draw>() as u64),
                }),
            }],
        });
        let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scenery buildings"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        // The streetlamps' light reads the G-buffer at group 2 too.
        let lamp_light = vfs_render::lamp_light_layout(d);
        let light_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scenery streetlamp light"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout), Some(&lamp_light)],
            immediate_size: 0,
        });
        // Roads, laid as decals, read it at group 2 as the decal stage binds it.
        let decals = vfs_render::decal_layout(d);
        let road_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scenery roads"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout), Some(&decals)],
            immediate_size: 0,
        });
        // And their wet finish reads only the depth there.
        let wet_decals = vfs_render::wet_decal_layout(d);
        let wet_road_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scenery wet roads"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout), Some(&wet_decals)],
            immediate_size: 0,
        });
        // The frame's unit of radiance, for the night windows' light, the windows' storeys as
        // mesh.rs counts them, the roads' boxes as roads.rs places them, and the streetlamps'
        // light.
        let constants = format!("const NITS_PER_UNIT: f32 = {:?};\n", vfs_render::NITS_PER_UNIT)
            + &format!("const STOREY_M: f32 = {:?};\n", crate::mesh::STOREY_M as f32)
            + &format!("const ROAD_BOX_M: f32 = {:?};\n", crate::roads::ROAD_BOX_M as f32)
            + &format!("const CROSSWALK_BAR_M: f32 = {:?};\n", crate::roads::CROSSWALK_BAR_M as f32)
            + &lamp_pool_constants()
            + &crate::trees::tree_constants();
        let sources = vec![
            VIEW_WGSL.into(),
            SNOW_MAP_WGSL.into(),
            FOG_WGSL.into(),
            constants.into(),
            LAMP_POOLS_WGSL.into(),
            SHADER.into(),
        ];
        let pipelines = Hot::new(gpu, "scenery buildings", sources, move |gpu, source| {
            let d = &gpu.device;
            let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("scenery buildings"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let targets = gbuffer_targets();
            // The G-buffer's pipelines cull back faces; the shadow's draws both, depth only.
            let gbuffer_attrs = wgpu::vertex_attr_array![0=>Float32x3,1=>Snorm8x4,2=>Unorm8x4];
            let shadow_attrs = wgpu::vertex_attr_array![0=>Float32x3];
            let pipeline = |label, gbuffer: bool, depth| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(if gbuffer { "vs_main" } else { "vs_shadow" }),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<BuildingVertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: if gbuffer { &gbuffer_attrs } else { &shadow_attrs },
                        })],
                    },
                    fragment: gbuffer.then(|| wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs_main"),
                        compilation_options: Default::default(),
                        targets: &targets,
                    }),
                    primitive: wgpu::PrimitiveState {
                        cull_mode: gbuffer.then_some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(depth),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            // Streetlamps and their pools: additive, over the lit frame, behind nearer surfaces.
            let [light, lamps] = lamp_pipelines(d, &layout, &light_layout, &module, "vs_light", "vs_lamp");
            // Trees: a unit shape per vertex, a tree per instance. Both sides drawn: their shapes
            // are closed, and the depth test hides the far sides.
            let tree_buffers = [
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<TreeVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Tree>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        3=>Float32x3,4=>Float32,5=>Float32,6=>Float32,7=>Uint32,8=>Float32
                    ],
                }),
            ];
            let tree_pipeline =
                |label, entry, fragment: Option<(&str, &[Option<wgpu::ColorTargetState>])>, depth| {
                    d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some(label),
                        layout: Some(&layout),
                        vertex: wgpu::VertexState {
                            module: &module,
                            entry_point: Some(entry),
                            compilation_options: Default::default(),
                            buffers: &tree_buffers,
                        },
                        fragment: fragment.map(|(fs, targets)| wgpu::FragmentState {
                            module: &module,
                            entry_point: Some(fs),
                            compilation_options: Default::default(),
                            targets,
                        }),
                        primitive: wgpu::PrimitiveState::default(),
                        depth_stencil: Some(depth),
                        multisample: wgpu::MultisampleState::default(),
                        multiview_mask: None,
                        cache: None,
                    })
                };
            // Roads: a box a segment, by its back faces, over the G-buffer's albedo, and in the
            // rain its wet finish over the normal's and emissive's alphas.
            let road_target = [Some(decal_target())];
            let wet_targets = wet_decal_targets();
            let road_pipeline = |label, layout, entry, targets| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs_road"),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: size_of::<RoadSegment>() as u64,
                            step_mode: wgpu::VertexStepMode::Instance,
                            attributes: &wgpu::vertex_attr_array![
                                0=>Float32x3,1=>Float32,2=>Float32x3,3=>Float32,4=>Uint32
                            ],
                        })],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        targets,
                    }),
                    primitive: wgpu::PrimitiveState {
                        cull_mode: Some(wgpu::Face::Front),
                        ..Default::default()
                    },
                    depth_stencil: Some(decal_depth_state()),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let roads = road_pipeline("scenery roads", &road_layout, "fs_road", &road_target[..]);
            // Traffic's lights, over the lit frame as the streetlamps' fixtures are.
            let traffic_target = [Some(transparent_target())];
            let traffic = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("scenery traffic"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_traffic"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<RoadSegment>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0=>Float32x3,1=>Float32,2=>Float32x3,3=>Float32,4=>Uint32
                        ],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_lamp"),
                    compilation_options: Default::default(),
                    targets: &traffic_target,
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(transparent_depth_state()),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });
            let wet_roads =
                road_pipeline("scenery wet roads", &wet_road_layout, "fs_road_wet", &wet_targets[..]);
            let shadow_depth = wgpu::DepthStencilState {
                format: SHADOW_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState { constant: 4, slope_scale: 3.0, clamp: 0.0 },
            };
            Pipelines {
                roads,
                wet_roads,
                traffic,
                lamps,
                light,
                trees: tree_pipeline("scenery trees", "vs_tree", Some(("fs_tree", &targets)), depth_state()),
                tree_shadow: tree_pipeline(
                    "scenery tree shadow",
                    "vs_tree_shadow_solid",
                    None,
                    shadow_depth.clone(),
                ),
                tree_shadow_thin: tree_pipeline(
                    "scenery tree shadow thin",
                    "vs_tree_shadow",
                    Some(("fs_tree_shadow", &[])),
                    shadow_depth.clone(),
                ),
                buildings: pipeline("scenery buildings", true, depth_state()),
                // As the airport's asphalt: in front of the terrain's coarser drape at range.
                water: pipeline(
                    "scenery water",
                    true,
                    wgpu::DepthStencilState {
                        bias: wgpu::DepthBiasState { constant: 8, slope_scale: 1.5, clamp: 0.0 },
                        ..depth_state()
                    },
                ),
                // Buildings into the sun's cascades, biased by slope as the terrain is, so a
                // lit wall or roof doesn't shadow itself.
                shadow: pipeline("scenery shadow", false, shadow_depth),
            }
        });
        let shapes = tree_shapes();
        let shape_buffer = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tree shapes"),
            size: std::mem::size_of_val(shapes.vertices.as_slice()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&shape_buffer, 0, bytemuck::cast_slice(&shapes.vertices));
        let shape_indices = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tree shape indices"),
            size: (std::mem::size_of_val(shapes.indices.as_slice()) as u64).next_multiple_of(4),
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut index_bytes = bytemuck::cast_slice::<u16, u8>(&shapes.indices).to_vec();
        index_bytes.resize(index_bytes.len().next_multiple_of(4), 0);
        gpu.queue.write_buffer(&shape_indices, 0, &index_bytes);
        let tree_shapes = (shape_buffer, shape_indices, shapes);
        let road_box = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("road box indices"),
            size: size_of_val(&ROAD_BOX) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&road_box, 0, bytemuck::cast_slice(&ROAD_BOX));
        Self {
            link,
            pipelines,
            draw_buffer,
            draw_group,
            stride,
            resident: BTreeMap::new(),
            draws: Vec::new(),
            tree_draws: Vec::new(),
            road_draws: Vec::new(),
            traffic_draws: Vec::new(),
            road_box,
            roads: true,
            traffic: true,
            tree_casters: Default::default(),
            tree_shapes,
            casters: Default::default(),
            caster_tall_only: [false; 3],
            ripples: None,
            deferred: BTreeMap::new(),
            budget: MAX_RESIDENT_BYTES,
            evictions: 0,
            serial: 0,
            error: None,
            uploads: 0,
            pace: Pace::default(),
            uplight: (0, Arc::from([])),
            uplight_from: Vec::new(),
        }
    }
    /// Leaves the roads out, for tests of what lies on them.
    #[cfg(test)]
    pub(crate) fn test_without_roads(mut self) -> Self {
        self.roads = false;
        self
    }
    /// Leaves the traffic out, for tests of the roads' own light at night.
    #[cfg(test)]
    pub(crate) fn test_without_traffic(mut self) -> Self {
        self.traffic = false;
        self
    }
    #[cfg(test)]
    pub(crate) fn test_budget(mut self, bytes: usize) -> Self {
        self.budget = bytes;
        self
    }
    #[cfg(test)]
    pub(crate) fn resident_keys(&self) -> Vec<TileKey> {
        self.resident.keys().copied().collect()
    }
    #[cfg(test)]
    pub(crate) fn shadow_casters(&self, cascade: usize) -> (bool, Vec<TileKey>) {
        (self.caster_tall_only[cascade], self.casters[cascade].iter().map(|&(k, _)| k).collect())
    }
    #[cfg(test)]
    pub(crate) fn broadleaves_thin(&self, key: TileKey) -> bool {
        self.resident.get(&key).is_some_and(|r| r.broadleaves_thin)
    }
    fn room(&self, key: TileKey, bytes: usize, centre: DVec3, focus: DVec3) -> Option<Vec<TileKey>> {
        let used = self.resident.iter().filter(|(k, _)| **k != key).map(|(_, r)| r.bytes).sum();
        vfs_world::residency::make_room(
            used,
            self.budget,
            key,
            bytes,
            standing(key, centre, focus),
            self.resident
                .iter()
                .filter(|(k, _)| **k != key)
                .map(|(k, r)| (*k, r.bytes, standing(*k, r.centre, focus))),
        )
    }
    pub fn resident_tiles(&self) -> usize {
        self.resident.len()
    }
    pub fn triangles(&self) -> usize {
        self.resident.values().map(|r| r.count as usize / 3).sum()
    }
}
/// How a tile stands for room on the GPU: by its squared distance from the focus, nearest first,
/// but a far-sea tile ahead of them all. Its nine tiles hold a few hundred kilobytes and the sea to
/// the horizon, where Boston's buildings fill the budget and would otherwise always push the far
/// sea, the farthest, out.
pub(crate) fn standing(key: TileKey, centre: DVec3, focus: DVec3) -> f64 {
    if key.z == FAR_SEA_ZOOM { 0.0 } else { centre.distance_squared(focus) }
}
fn planes(view: &FrameView) -> [Vec4; 4] {
    let m = view.view_proj;
    let (a, b, w) = (m.row(0), m.row(1), m.row(3));
    [w + a, w - a, w + b, w - b].map(|p| p / p.truncate().length())
}
impl GeometryPass for Buildings {
    fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipelines.refresh(gpu, reloads);
    }
    fn uplight(&self) -> Option<(u64, Arc<[Uplight]>)> {
        Some((self.uplight.0, Arc::clone(&self.uplight.1)))
    }
    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        let (serial, wanted, focus, (exclusion_serial, near_serial)) = self.link.snapshot(view.eye_ecef);
        // A same-generation refresh keeps the previous resident until its replacement arrives.
        // Region removal and generation changes still drop it immediately.
        self.resident.retain(|k, r| wanted.get(k).is_some_and(|t| t.generation == r.tile.generation));
        self.deferred.retain(|k, r| wanted.get(k).is_some_and(|t| Arc::ptr_eq(t, &r.tile)));
        if serial != self.serial {
            self.serial = serial;
            self.error = None;
        }
        // A paced number of bounded CPU results is uploaded in a frame, one at 60 frames a second.
        // Sampling/meshing never occurs here. Stale results from superseded exclusion masks or
        // unwant'd tiles are drained immediately and don't count.
        let mut allowance = self.pace.next(TILE_UPLOADS_PER_FRAME, MAX_TILE_UPLOADS);
        while allowance > 0
            && let Some(ready) = self.link.poll()
        {
            let key = ready.tile.key;
            if ready.exclusion_serial != exclusion_serial
                || (key.z == FAR_SEA_ZOOM && ready.near_serial != near_serial)
                || !wanted.get(&key).is_some_and(|t| Arc::ptr_eq(t, &ready.tile))
            {
                continue;
            }
            self.deferred.remove(&key);
            match ready.result {
                Err(e) => self.error = Some(e.to_string()),
                Ok(mesh) => {
                    let vertex_bytes = mesh.vertices.len() * size_of::<BuildingVertex>();
                    let index_bytes = mesh.indices.as_bytes();
                    let bytes = mesh.gpu_bytes();
                    if vertex_bytes as u64 > gpu.device.limits().max_buffer_size
                        || index_bytes.len() as u64 > gpu.device.limits().max_buffer_size
                        || bytes > self.budget
                    {
                        self.error = Some("Building tile exceeds the scenery capacity".into());
                    } else if bytes == 0 {
                        self.resident.remove(&key);
                    } else if let Some(victims) = self.room(key, bytes, mesh.centre, focus) {
                        for victim in victims {
                            let r = self.resident.remove(&victim).unwrap();
                            self.deferred.insert(
                                victim,
                                Deferred { tile: r.tile, centre: r.centre, bytes: r.bytes, requested: false },
                            );
                            self.evictions = self.evictions.saturating_add(1);
                        }
                        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("building tile vertices"),
                            size: vertex_bytes as u64,
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&mesh.vertices));
                        let index = if index_bytes.is_empty() {
                            None
                        } else {
                            let index = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("building tile indices"),
                                size: index_bytes.len() as u64,
                                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                                mapped_at_creation: false,
                            });
                            gpu.queue.write_buffer(&index, 0, index_bytes);
                            Some((index, mesh.indices.chunks().to_vec()))
                        };
                        self.uploads += 1;
                        let z = zenith(mesh.centre);
                        let broadleaf_msl =
                            broadleaf_msl_range(&mesh.trees, mesh.tree_stats.conifers, mesh.centre_msl, z);
                        self.resident.insert(
                            key,
                            Resident {
                                tile: ready.tile,
                                detail: mesh.detail,
                                buffer,
                                index,
                                count: mesh.element_count() as u32,
                                low_first: mesh.low_first as u32,
                                water_first: mesh.water_first as u32,
                                lamps: lamp_buffer(gpu, &mesh.lamps),
                                trees: tree_buffer(gpu, &mesh.trees, mesh.tree_stats.conifers),
                                broadleaf_msl,
                                broadleaves_thin: false,
                                trees_far: true,
                                roads: road_buffer(gpu, &mesh.roads),
                                traffic: traffic_ranges(&mesh.roads),
                                uplight: mesh.lamps.iter().map(|lamp| lamp.uplight(mesh.centre)).collect(),
                                upload: self.uploads,
                                zenith: z,
                                lat_deg: vfs_core::geodesy::from_ecef(mesh.centre.to_array()).lat.to_degrees()
                                    as f32,
                                centre_msl: mesh.centre_msl,
                                centre: mesh.centre,
                                bounds: mesh.bounds,
                                bytes,
                                buildings: mesh.stats.buildings,
                            },
                        );
                    } else {
                        // Normal capacity pressure is not an error. Metadata permits a future
                        // focus change to request this tile again without retaining CPU meshes.
                        self.deferred.insert(
                            key,
                            Deferred { tile: ready.tile, centre: mesh.centre, bytes, requested: false },
                        );
                    }
                }
            }
            allowance -= 1;
        }
        // One retry in flight: unchanged focus/demand cannot cause a rebuild/eviction loop.
        if !self.deferred.values().any(|d| d.requested) {
            let next = self
                .deferred
                .iter()
                .filter(|(k, d)| self.room(**k, d.bytes, d.centre, focus).is_some())
                .min_by(|(a, x), (b, y)| {
                    standing(**a, x.centre, focus).total_cmp(&standing(**b, y.centre, focus)).then(a.cmp(b))
                })
                .map(|(k, _)| *k);
            if let Some(key) = next {
                self.deferred.get_mut(&key).unwrap().requested = true;
                self.link.retry(key);
            }
        }
        self.draws.clear();
        self.tree_draws.clear();
        self.road_draws.clear();
        self.traffic_draws.clear();
        // Traffic shows once the sun is down, as the streetlamps come on.
        let night = view.sun_ecef.as_dvec3().dot(view.eye_ecef.normalize()) < (-1.0_f64).to_radians().sin();
        self.tree_casters.iter_mut().for_each(Vec::clear);
        self.casters.iter_mut().for_each(Vec::clear);
        self.caster_tall_only =
            view.cascades.map_or([false; 3], |c| c.texels.map(|t| t > FULL_SHADOW_TEXEL_M));
        let planes = planes(view);
        if self.ripples.is_none_or(|f| f.origin.distance(view.eye_ecef) > RIPPLE_FRAME_REACH_M) {
            self.ripples = Some(RippleFrame::at(view.eye_ecef));
        }
        let ripples = self.ripples.unwrap_or_else(|| RippleFrame::at(view.eye_ecef));
        // Every resident tile has a slot, as one the camera doesn't see can still cast into it.
        let mut uniforms = vec![0_u8; self.resident.len() * self.stride as usize];
        let per_pixel = view.fov_y / view.viewport.1.max(1) as f32;
        let day_of_year = self.link.day_of_year();
        // Each tile's trees in their simple shapes once it lies farther than TREE_DETAIL_M, in the
        // G-buffer and the cascades alike, so a tree's shadow is its own shape's; and whether any
        // broadleaf on the tile can thin on `day_of_year` (so full-leaf tiles keep the depth-only
        // shadow pipeline).
        for r in self.resident.values_mut() {
            r.trees_far = r.bounds.0.distance(view.eye_ecef) - r.bounds.1 > TREE_DETAIL_M;
            r.broadleaves_thin =
                r.broadleaf_msl.is_some_and(|(lo, hi)| broadleaves_can_thin(day_of_year, r.lat_deg, lo, hi));
        }
        for (slot, (&key, r)) in self.resident.iter().enumerate() {
            let origin = (r.centre - view.eye_ecef).as_vec3().extend(0.0).to_array();
            let [east, north, up] = ripples.axes(r.centre);
            let lamp = r.zenith.extend(per_pixel).to_array();
            let season = [day_of_year, r.lat_deg, r.centre_msl, 0.0];
            let draw = Draw { origin, east, north, up, lamp, season };
            let at = slot * self.stride as usize;
            uniforms[at..at + size_of::<Draw>()].copy_from_slice(bytemuck::bytes_of(&draw));
            let slot = slot as u32;
            let relative = (r.bounds.0 - view.eye_ecef).as_vec3();
            let radius = r.bounds.1 as f32;
            let reach = f64::from(relative.length()) - r.bounds.1;
            if !planes.iter().any(|p| p.truncate().dot(relative) + p.w < -radius) {
                self.draws.push((key, slot));
                if r.trees.is_some() && reach < TREE_RANGE_M {
                    self.tree_draws.push((key, slot));
                }
                if self.roads && r.roads.is_some() && reach < ROAD_RANGE_M {
                    self.road_draws.push((key, slot));
                }
                if night && self.roads && self.traffic && r.roads.is_some() && reach < TRAFFIC_RANGE_M {
                    self.traffic_draws.push((key, slot, reach < ROAD_RANGE_M));
                }
            }
            // Buildings cast; water doesn't. Trees cast into the finer cascades within
            // TREE_RANGE_M (matching vs_tree_shadow's per-vertex cutoff), whether or not the tile
            // holds any buildings.
            if let Some(cascades) = view.cascades {
                for i in 0..3 {
                    if !cascades.touches(i, relative, radius) {
                        continue;
                    }
                    let end = if self.caster_tall_only[i] { r.low_first } else { r.water_first };
                    if end > 0 && cascades.texels[i] <= SHADOW_TEXEL_M {
                        self.casters[i].push((key, slot));
                    }
                    if r.trees.is_some() && reach < TREE_RANGE_M && cascades.texels[i] <= TREE_SHADOW_TEXEL_M
                    {
                        self.tree_casters[i].push((key, slot));
                    }
                }
            }
        }
        if !uniforms.is_empty() {
            gpu.queue.write_buffer(&self.draw_buffer, 0, &uniforms);
        }
        // The streetlamps' light going up, gathered again whenever the resident tiles change.
        let from: Vec<(TileKey, u64)> = self.resident.iter().map(|(&k, r)| (k, r.upload)).collect();
        if from != self.uplight_from {
            let all: Vec<Uplight> = self.resident.values().flat_map(|r| r.uplight.iter().copied()).collect();
            self.uplight = (self.uplight.0 + 1, all.into());
            self.uplight_from = from;
        }
        self.link.gpu_status(|s| {
            s.gpu_tiles = self.resident.len();
            s.far_tiles = self.resident.values().filter(|r| r.detail == Detail::Far).count();
            s.gpu_bytes = self.resident.values().map(|r| r.bytes).sum();
            s.buildings = self.resident.values().map(|r| r.buildings).sum();
            s.lamps = self.resident.values().filter_map(|r| r.lamps.as_ref()).map(|(_, n)| *n as usize).sum();
            s.trees =
                self.resident.values().filter_map(|r| r.trees.as_ref()).map(|(_, _, n)| *n as usize).sum();
            s.deferred_tiles = self.deferred.len();
            s.evictions = self.evictions;
            s.gpu_error = self.error.clone();
        });
    }
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        // Each tile's buildings, then its water: one run at the end of its mesh.
        for (pipeline, water) in [(&self.pipelines.buildings, false), (&self.pipelines.water, true)] {
            pass.set_pipeline(pipeline);
            for &(key, slot) in &self.draws {
                let r = &self.resident[&key];
                self.draw_range(pass, r, slot, if water { r.water_first..r.count } else { 0..r.water_first });
            }
        }
        // The trees of those near enough.
        self.draw_trees(pass, &self.pipelines.trees, &self.tree_draws);
    }
    fn draw_decals(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_roads(pass, &self.pipelines.roads);
    }
    fn draw_wet_decals(&self, pass: &mut wgpu::RenderPass<'_>) {
        self.draw_roads(pass, &self.pipelines.wet_roads);
    }
    fn draw_lamp_light(&self, pass: &mut wgpu::RenderPass<'_>) {
        // Every visible tile's streetlamps' light on the surfaces it reaches.
        self.draw_lamps(pass, &self.pipelines.light);
    }
    fn draw_transparent(&self, pass: &mut wgpu::RenderPass<'_>) {
        // And the fixtures.
        self.draw_lamps(pass, &self.pipelines.lamps);
        // And at night the traffic's lights.
        if !self.traffic_draws.is_empty() {
            pass.set_pipeline(&self.pipelines.traffic);
            for &(key, slot, near) in &self.traffic_draws {
                let r = &self.resident[&key];
                let Some((buffer, _)) = &r.roads else { continue };
                pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
                pass.set_vertex_buffer(0, buffer.slice(..));
                for (i, range) in r.traffic.iter().enumerate() {
                    if (i == 1 || near) && !range.is_empty() {
                        pass.draw(0..TRAFFIC_VERTICES, range.clone());
                    }
                }
            }
        }
    }
    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, target: ShadowTarget) {
        let ShadowTarget::Terrain(index) = target else { return };
        let Some(casters) = self.casters.get(index as usize) else { return };
        let tall_only = self.caster_tall_only[index as usize];
        if !casters.is_empty() {
            pass.set_pipeline(&self.pipelines.shadow);
            for &(key, slot) in casters {
                let r = &self.resident[&key];
                let end = if tall_only { r.low_first } else { r.water_first };
                self.draw_range(pass, r, slot, 0..end);
            }
        }
        // Trees cast too; the shader leaves out those past the range.
        self.draw_tree_shadows(pass, &self.tree_casters[index as usize]);
    }
}
/// The ellipsoid's normal at `point`.
pub(crate) fn zenith(point: DVec3) -> glam::Vec3 {
    let g = vfs_core::geodesy::from_ecef(point.to_array());
    let (lat, lon) = (g.lat, g.lon);
    glam::Vec3::new((lat.cos() * lon.cos()) as f32, (lat.cos() * lon.sin()) as f32, lat.sin() as f32)
}
/// Min and max MSL of the broadleaf trees (`trees[conifers..]`), using the same zenith projection
/// as `scenery.wgsl`. Returns `None` if the tile has no broadleaves.
fn broadleaf_msl_range(
    trees: &[Tree],
    conifers: usize,
    centre_msl: f32,
    z: glam::Vec3,
) -> Option<(f32, f32)> {
    let broadleaves = trees.get(conifers..)?;
    if broadleaves.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for t in broadleaves {
        let msl = centre_msl + glam::Vec3::from(t.foot).dot(z);
        lo = lo.min(msl);
        hi = hi.max(msl);
    }
    Some((lo, hi))
}
/// A tile's trees as an instance buffer, with how many are conifers (first) and how many in all,
/// or none.
fn tree_buffer(gpu: &Gpu, trees: &[Tree], conifers: usize) -> Option<(wgpu::Buffer, u32, u32)> {
    if trees.is_empty() {
        return None;
    }
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scenery trees"),
        size: std::mem::size_of_val(trees) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(trees));
    Some((buffer, conifers as u32, trees.len() as u32))
}
/// The ranges of a tile's road segments (ordered by rank) carrying traffic: its residential
/// streets' (rank 3), then its main roads' (tertiary to motorway, ranks 4 to 8).
fn traffic_ranges(roads: &[RoadSegment]) -> [std::ops::Range<u32>; 2] {
    let first = |rank: u32| roads.partition_point(|r| r.rank() < rank) as u32;
    [first(3)..first(4), first(4)..first(9)]
}
/// A tile's road segments as an instance buffer, or none.
fn road_buffer(gpu: &Gpu, roads: &[RoadSegment]) -> Option<(wgpu::Buffer, u32)> {
    if roads.is_empty() {
        return None;
    }
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scenery roads"),
        size: std::mem::size_of_val(roads) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(roads));
    Some((buffer, roads.len() as u32))
}
/// A tile's streetlamps as an instance buffer, or none.
fn lamp_buffer(gpu: &Gpu, lamps: &[StreetLamp]) -> Option<(wgpu::Buffer, u32)> {
    if lamps.is_empty() {
        return None;
    }
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scenery streetlamps"),
        size: std::mem::size_of_val(lamps) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(lamps));
    Some((buffer, lamps.len() as u32))
}
impl Buildings {
    /// Draws the trees of `tiles` with `pipeline`: each tile's conifers, then its broadleaves.
    fn draw_trees(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        tiles: &[(TileKey, u32)],
    ) {
        let (shapes, indices, ranges) = &self.tree_shapes;
        let mut set = false;
        for &(key, slot) in tiles {
            let r = &self.resident[&key];
            let Some((buffer, conifers, count)) = &r.trees else { continue };
            let (conifer, broadleaf) = if r.trees_far {
                (ranges.far_conifer.clone(), ranges.far_broadleaf.clone())
            } else {
                (ranges.conifer.clone(), ranges.broadleaf.clone())
            };
            if !set {
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, shapes.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
                set = true;
            }
            pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
            pass.set_vertex_buffer(1, buffer.slice(..));
            if *conifers > 0 {
                pass.draw_indexed(conifer, 0, 0..*conifers);
            }
            if count > conifers {
                pass.draw_indexed(broadleaf, 0, *conifers..*count);
            }
        }
    }
    /// Draws tree shadow casters for `tiles`: conifers and full-leaf broadleaves use the
    /// depth-only `tree_shadow` pipeline (early-Z preserved); only tiles whose broadleaves can
    /// thin on the current day draw their broadleaves with `tree_shadow_thin`.
    fn draw_tree_shadows(&self, pass: &mut wgpu::RenderPass<'_>, tiles: &[(TileKey, u32)]) {
        let (shapes, indices, ranges) = &self.tree_shapes;
        let mut buffers_set = false;
        let mut solid_set = false;
        let mut any_thin = false;
        for &(key, slot) in tiles {
            let r = &self.resident[&key];
            let Some((buffer, conifers, count)) = &r.trees else { continue };
            let has_broadleaves = count > conifers;
            let draw_solid_broadleaves = has_broadleaves && !r.broadleaves_thin;
            if has_broadleaves && r.broadleaves_thin {
                any_thin = true;
            }
            if *conifers == 0 && !draw_solid_broadleaves {
                continue;
            }
            if !solid_set {
                pass.set_pipeline(&self.pipelines.tree_shadow);
                pass.set_vertex_buffer(0, shapes.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
                buffers_set = true;
                solid_set = true;
            }
            let (conifer, broadleaf) = if r.trees_far {
                (ranges.far_conifer.clone(), ranges.far_broadleaf.clone())
            } else {
                (ranges.conifer.clone(), ranges.broadleaf.clone())
            };
            pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
            pass.set_vertex_buffer(1, buffer.slice(..));
            if *conifers > 0 {
                pass.draw_indexed(conifer, 0, 0..*conifers);
            }
            if draw_solid_broadleaves {
                pass.draw_indexed(broadleaf, 0, *conifers..*count);
            }
        }
        if !any_thin {
            return;
        }
        pass.set_pipeline(&self.pipelines.tree_shadow_thin);
        if !buffers_set {
            pass.set_vertex_buffer(0, shapes.slice(..));
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
        }
        for &(key, slot) in tiles {
            let r = &self.resident[&key];
            if !r.broadleaves_thin {
                continue;
            }
            let Some((buffer, conifers, count)) = &r.trees else { continue };
            if count <= conifers {
                continue;
            }
            let broadleaf = if r.trees_far { ranges.far_broadleaf.clone() } else { ranges.broadleaf.clone() };
            pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.draw_indexed(broadleaf, 0, *conifers..*count);
        }
    }
    /// Draws the roads of tiles near enough with `pipeline`, a box a segment, paths first.
    fn draw_roads(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        if self.road_draws.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_index_buffer(self.road_box.slice(..), wgpu::IndexFormat::Uint16);
        for &(key, slot) in &self.road_draws {
            let Some((buffer, count)) = &self.resident[&key].roads else { continue };
            pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw_indexed(0..ROAD_BOX.len() as u32, 0, 0..*count);
        }
    }
    /// Draws every visible tile's streetlamps with `pipeline`, one instance each.
    fn draw_lamps(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        pass.set_pipeline(pipeline);
        for &(key, slot) in &self.draws {
            let Some((buffer, count)) = &self.resident[&key].lamps else { continue };
            pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..*count);
        }
    }
    /// Draws elements `range` of a resident tile whose origin is in `slot`.
    fn draw_range(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        r: &Resident,
        slot: u32,
        range: std::ops::Range<u32>,
    ) {
        if range.is_empty() {
            return;
        }
        pass.set_bind_group(1, &self.draw_group, &[(u64::from(slot) * self.stride) as u32]);
        if let Some((index, chunks)) = &r.index {
            pass.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint16);
            // Each chunk's part of the range, its indices counted from its first vertex: the
            // vertex buffer is bound from there (a base vertex would do, but WebGL2 lacks it).
            for (k, &(first, base)) in chunks.iter().enumerate() {
                let end = chunks.get(k + 1).map_or(r.count, |next| next.0);
                let (start, stop) = (range.start.max(first), range.end.min(end));
                if start < stop {
                    let offset = u64::from(base) * size_of::<BuildingVertex>() as u64;
                    pass.set_vertex_buffer(0, r.buffer.slice(offset..));
                    pass.draw_indexed(start..stop, 0, 0..1);
                }
            }
        } else {
            pass.set_vertex_buffer(0, r.buffer.slice(..));
            pass.draw(range, 0..1);
        }
    }
}

#[cfg(test)]
mod shader_tests {
    use super::*;

    /// Shader hot reload looks for the shader where it was embedded from.
    #[test]
    fn hot_reload_finds_the_shader_it_was_built_from() {
        assert_eq!(std::fs::read_to_string(SHADER.path).unwrap(), SHADER.text);
    }

    /// What the shader animates by the clock repeats a whole number of times in the clock's
    /// cycle, so the clock's wrap doesn't show: the surf's waves, the whitecaps' lives and the
    /// gusts' drift.
    #[test]
    fn the_waters_periods_divide_the_clocks_cycle() {
        for name in ["SURF_PERIOD_S", "WHITECAP_LIFE_S", "GUST_DRIFT_S"] {
            let start = format!("const {name}: f32 = ");
            let line = SHADER.text.lines().find(|line| line.starts_with(&start)).expect(name);
            let period: f32 = line[start.len()..].trim_end_matches(';').parse().expect(name);
            let times = vfs_render::CLOCK_WRAP_S / period;
            assert!((times - times.round()).abs() < 1e-4, "{name} {period} s: {times} times a cycle");
        }
    }

    /// A point on two tiles' shared edge lies at one place on the ripple plane whichever tile
    /// draws it, as the shader works it out from each tile's axes and its tile-relative position,
    /// so ripples run on across the seam. The plane here is laid out 20 km away.
    #[test]
    fn neighbouring_tiles_place_their_shared_edge_alike_on_the_ripple_plane() {
        use vfs_world::tiles::TileKey;
        let west = TileKey { z: 14, x: 4960, y: 6059 };
        let east = TileKey { x: west.x + 1, ..west };
        let (lat, lon) = crate::mesh::geo(west, glam::DVec2::new(4096.0, 1000.0), 4096);
        let point = glam::DVec3::from(vfs_core::geodesy::to_ecef(lat, lon, 2.0));
        let centre = crate::mesh::tile_centre(west);
        let frame = RippleFrame::at(centre + glam::DVec3::new(12_000.0, -16_000.0, 0.0));
        let place = |tile: TileKey| {
            let centre = crate::mesh::tile_centre(tile);
            let local = (point - centre).as_vec3();
            frame.axes(centre).map(|a| glam::Vec3::from_slice(&a[..3]).dot(local) + a[3])
        };
        let (a, b) = (place(west), place(east));
        assert!((a[0] - b[0]).abs() < 0.005 && (a[1] - b[1]).abs() < 0.005, "{a:?} against {b:?}");
    }

    /// CPU range culling for tree draws and shadow casters must agree with `scenery.wgsl`.
    #[test]
    fn cpu_tree_range_matches_shader() {
        let prefix = "const TREE_RANGE_M: f32 = ";
        let line = SHADER.text.lines().find(|line| line.starts_with(prefix)).expect("TREE_RANGE_M in shader");
        let shader_range: f64 =
            line[prefix.len()..].trim_end_matches(';').parse().expect("parse TREE_RANGE_M");
        assert!((shader_range - TREE_RANGE_M).abs() < 1e-6, "shader {shader_range} vs cpu {TREE_RANGE_M}");
    }
}
