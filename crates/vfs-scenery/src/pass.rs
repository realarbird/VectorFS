use crate::*;
use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec4};
use std::{collections::BTreeMap, num::NonZeroU64, sync::Arc};
use vfs_render::{FrameView, GeometryPass, Gpu, VIEW_WGSL, depth_state, gbuffer_targets};
use vfs_world::{tiles::TileKey, vector::VectorTile};
const SHADER: &str = include_str!("scenery.wgsl");
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Draw {
    origin: [f32; 4],
}
struct Resident {
    tile: Arc<VectorTile>,
    buffer: wgpu::Buffer,
    count: u32,
    centre: DVec3,
    bounds: (DVec3, f64),
    bytes: usize,
    buildings: usize,
}
pub struct Buildings {
    link: Arc<SceneryLink>,
    pipeline: wgpu::RenderPipeline,
    draw_buffer: wgpu::Buffer,
    draw_group: wgpu::BindGroup,
    stride: u64,
    resident: BTreeMap<TileKey, Resident>,
    draws: Vec<TileKey>,
    blocked: BTreeMap<TileKey, usize>,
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
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scenery buildings"),
            source: wgpu::ShaderSource::Wgsl([VIEW_WGSL, SHADER].concat().into()),
        });
        let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scenery buildings"),
            bind_group_layouts: &[Some(view_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scenery buildings"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<BuildingVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &gbuffer_targets(),
            }),
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(depth_state()),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            link,
            pipeline,
            draw_buffer,
            draw_group,
            stride,
            resident: BTreeMap::new(),
            draws: Vec::new(),
            blocked: BTreeMap::new(),
            serial: 0,
            error: None,
        }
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
    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        let (serial, wanted) = self.link.snapshot();
        self.resident.retain(|k, r| wanted.get(k).is_some_and(|t| Arc::ptr_eq(t, &r.tile)));
        if serial != self.serial {
            self.serial = serial;
            for key in self.blocked.keys() {
                if wanted.contains_key(key) {
                    self.link.retry(*key);
                }
            }
            self.blocked.clear();
            self.error = None;
        }
        // At most one bounded CPU result is uploaded in a frame. Sampling/meshing never occurs here.
        if let Some(ready) = self.link.poll() {
            let key = ready.tile.key;
            if wanted.get(&key).is_some_and(|t| Arc::ptr_eq(t, &ready.tile)) {
                match ready.result {
                    Err(e) => self.error = Some(e.to_string()),
                    Ok(mesh) => {
                        let bytes = mesh.vertices.len() * size_of::<BuildingVertex>();
                        let old = self.resident.get(&key).map_or(0, |r| r.bytes);
                        let used = self.resident.values().map(|r| r.bytes).sum::<usize>() - old;
                        if bytes as u64 > gpu.device.limits().max_buffer_size
                            || used + bytes > MAX_RESIDENT_BYTES
                        {
                            self.blocked.insert(key, bytes);
                            self.error =
                                Some("Scenery GPU budget exceeded; reduce the wanted tile set".into());
                        } else if bytes == 0 {
                            self.resident.remove(&key);
                            self.blocked.remove(&key);
                        } else {
                            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("building tile"),
                                size: bytes as u64,
                                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                mapped_at_creation: false,
                            });
                            gpu.queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&mesh.vertices));
                            self.resident.insert(
                                key,
                                Resident {
                                    tile: ready.tile,
                                    buffer,
                                    count: mesh.vertices.len() as u32,
                                    centre: mesh.centre,
                                    bounds: mesh.bounds,
                                    bytes,
                                    buildings: mesh.stats.buildings,
                                },
                            );
                            self.blocked.remove(&key);
                        }
                    }
                }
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
            self.error.clone(),
        );
    }
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        for (i, k) in self.draws.iter().enumerate() {
            let r = &self.resident[k];
            pass.set_bind_group(1, &self.draw_group, &[(i as u64 * self.stride) as u32]);
            pass.set_vertex_buffer(0, r.buffer.slice(..));
            pass.draw(0..r.count, 0..1);
        }
    }
}
