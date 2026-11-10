use crate::*;
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec4};
use std::{collections::BTreeMap, num::NonZeroU64, sync::Arc};
use vfs_render::{
    FrameView, GeometryPass, Gpu, Hot, Reloads, Shader, VIEW_WGSL, depth_state, gbuffer_targets,
};
use vfs_world::{tiles::TileKey, vector::VectorTile};
const SHADER: Shader = vfs_render::shader!("scenery.wgsl");
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Draw {
    origin: [f32; 4],
}
/// Buildings and water from one module: the same shader, water with a depth bias so it stays over
/// the terrain's drape of the same ground.
struct Pipelines {
    buildings: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
}
struct Resident {
    tile: Arc<VectorTile>,
    buffer: wgpu::Buffer,
    index: Option<(wgpu::Buffer, wgpu::IndexFormat)>,
    count: u32,
    /// Elements from here on are water.
    water_first: u32,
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
    draws: Vec<TileKey>,
    deferred: BTreeMap<TileKey, Deferred>,
    budget: usize,
    evictions: u64,
    serial: u64,
    error: Option<String>,
}
impl Buildings {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout, link: Arc<SceneryLink>) -> Self {
        let d = &gpu.device;
        let stride = u64::from(d.limits().min_uniform_buffer_offset_alignment).max(16);
        let draw_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scenery draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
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
        let sources = vec![VIEW_WGSL.into(), SHADER.into()];
        let pipelines =
            Hot::new(gpu, "scenery buildings", sources, move |gpu, source| {
                let d = &gpu.device;
                let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("scenery buildings"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
                let pipeline =
                    |label, bias| {
                        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<BuildingVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Snorm8x4,2=>Unorm8x4],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &gbuffer_targets(),
                }),
                primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { bias, ..depth_state() }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
                    };
                Pipelines {
                    buildings: pipeline("scenery buildings", wgpu::DepthBiasState::default()),
                    // As the airport's asphalt: in front of the terrain's coarser drape at range.
                    water: pipeline(
                        "scenery water",
                        wgpu::DepthBiasState { constant: 8, slope_scale: 1.5, clamp: 0.0 },
                    ),
                }
            });
        Self {
            link,
            pipelines,
            draw_buffer,
            draw_group,
            stride,
            resident: BTreeMap::new(),
            draws: Vec::new(),
            deferred: BTreeMap::new(),
            budget: MAX_RESIDENT_BYTES,
            evictions: 0,
            serial: 0,
            error: None,
        }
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
    fn room(&self, key: TileKey, bytes: usize, centre: DVec3, focus: DVec3) -> Option<Vec<TileKey>> {
        let used = self.resident.iter().filter(|(k, _)| **k != key).map(|(_, r)| r.bytes).sum();
        crate::residency::make_room(
            used,
            self.budget,
            key,
            bytes,
            centre.distance_squared(focus),
            self.resident
                .iter()
                .filter(|(k, _)| **k != key)
                .map(|(k, r)| (*k, r.bytes, r.centre.distance_squared(focus))),
        )
    }
    pub fn resident_tiles(&self) -> usize {
        self.resident.len()
    }
    pub fn triangles(&self) -> usize {
        self.resident.values().map(|r| r.count as usize / 3).sum()
    }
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
    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        let (serial, wanted, focus) = self.link.snapshot(view.eye_ecef);
        // A same-generation refresh keeps the previous resident until its replacement arrives.
        // Region removal and generation changes still drop it immediately.
        self.resident.retain(|k, r| wanted.get(k).is_some_and(|t| t.generation == r.tile.generation));
        self.deferred.retain(|k, r| wanted.get(k).is_some_and(|t| Arc::ptr_eq(t, &r.tile)));
        if serial != self.serial {
            self.serial = serial;
            self.error = None;
        }
        // At most one bounded CPU result is uploaded in a frame. Sampling/meshing never occurs here.
        if let Some(ready) = self.link.poll() {
            let key = ready.tile.key;
            if wanted.get(&key).is_some_and(|t| Arc::ptr_eq(t, &ready.tile)) {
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
                                    Deferred {
                                        tile: r.tile,
                                        centre: r.centre,
                                        bytes: r.bytes,
                                        requested: false,
                                    },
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
                                let format = match &mesh.indices {
                                    BuildingIndices::U16 { .. } => wgpu::IndexFormat::Uint16,
                                    BuildingIndices::U32(_) => wgpu::IndexFormat::Uint32,
                                    BuildingIndices::None => unreachable!(),
                                };
                                Some((index, format))
                            };
                            self.resident.insert(
                                key,
                                Resident {
                                    tile: ready.tile,
                                    buffer,
                                    index,
                                    count: mesh.element_count() as u32,
                                    water_first: mesh.water_first as u32,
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
            }
        }
        // One retry in flight: unchanged focus/demand cannot cause a rebuild/eviction loop.
        if !self.deferred.values().any(|d| d.requested) {
            let next = self
                .deferred
                .iter()
                .filter(|(k, d)| self.room(**k, d.bytes, d.centre, focus).is_some())
                .min_by(|(a, x), (b, y)| {
                    x.centre
                        .distance_squared(focus)
                        .total_cmp(&y.centre.distance_squared(focus))
                        .then(a.cmp(b))
                })
                .map(|(k, _)| *k);
            if let Some(key) = next {
                self.deferred.get_mut(&key).unwrap().requested = true;
                self.link.retry(key);
            }
        }
        self.draws.clear();
        let planes = planes(view);
        let mut uniforms = vec![0_u8; self.resident.len() * self.stride as usize];
        for (&key, r) in &self.resident {
            let relative = (r.bounds.0 - view.eye_ecef).as_vec3();
            if planes.iter().any(|p| p.truncate().dot(relative) + p.w < -(r.bounds.1 as f32)) {
                continue;
            }
            let slot = self.draws.len();
            let origin = (r.centre - view.eye_ecef).as_vec3().extend(0.0).to_array();
            let at = slot * self.stride as usize;
            uniforms[at..at + size_of::<Draw>()].copy_from_slice(bytemuck::bytes_of(&Draw { origin }));
            self.draws.push(key);
        }
        if !uniforms.is_empty() {
            gpu.queue.write_buffer(&self.draw_buffer, 0, &uniforms);
        }
        self.link.gpu_status(
            self.resident.len(),
            self.resident.values().map(|r| r.bytes).sum(),
            self.resident.values().map(|r| r.buildings).sum(),
            self.deferred.len(),
            self.evictions,
            self.error.clone(),
        );
    }
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        // Each tile's buildings, then its water: one run at the end of its mesh.
        for (pipeline, water) in [(&self.pipelines.buildings, false), (&self.pipelines.water, true)] {
            pass.set_pipeline(pipeline);
            for (i, k) in self.draws.iter().enumerate() {
                let r = &self.resident[k];
                let range = if water { r.water_first..r.count } else { 0..r.water_first };
                if range.is_empty() {
                    continue;
                }
                pass.set_bind_group(1, &self.draw_group, &[(i as u64 * self.stride) as u32]);
                pass.set_vertex_buffer(0, r.buffer.slice(..));
                if let Some((index, format)) = &r.index {
                    pass.set_index_buffer(index.slice(..), *format);
                    pass.draw_indexed(range, 0, 0..1);
                } else {
                    pass.draw(range, 0..1);
                }
            }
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
}
