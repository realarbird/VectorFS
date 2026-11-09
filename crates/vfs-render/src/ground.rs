//! The reference ground: the WGS84 ellipsoid at height zero, tessellated in rings around the point
//! below the eye out past the horizon. It exercises lighting and aerial perspective at real scale
//! for the bench and smoke test, independent of streamed terrain.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use vfs_core::geodesy::{destination, from_ecef, ned_basis, to_ecef};

use crate::frame::{FrameView, GeometryPass, VIEW_WGSL, depth_state, gbuffer_targets};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader};

const GROUND: Shader = crate::shader!("shaders/ground.wgsl");
/// Ring radii grow geometrically from 5 m to beyond the horizon seen from 40 km.
const RINGS: usize = 120;
const FIRST_RING_M: f64 = 5.0;
const RING_GROWTH: f64 = 1.12;
const SEGMENTS: usize = 96;
const GRASS: [f32; 3] = [0.07, 0.09, 0.045];
const SOIL: [f32; 3] = [0.15, 0.13, 0.095];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GroundVertex {
    position: [f32; 3],
    normal: [f32; 3],
    albedo: [f32; 3],
}

pub struct ReferenceGround {
    pipeline: Hot<wgpu::RenderPipeline>,
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    vertices: Vec<GroundVertex>,
}

impl ReferenceGround {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        let device = &gpu.device;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("reference ground"),
            bind_group_layouts: &[Some(view_layout)],
            immediate_size: 0,
        });
        let sources = vec![VIEW_WGSL.into(), GROUND.into()];
        let pipeline = Hot::new(gpu, "reference ground", sources, move |gpu, source| {
            let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("reference ground"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("reference ground"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<GroundVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &gbuffer_targets(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(depth_state()),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });

        let columns = SEGMENTS + 1;
        let mut indices: Vec<u32> = Vec::with_capacity((RINGS - 1) * SEGMENTS * 6);
        for ring in 0..RINGS - 1 {
            for segment in 0..SEGMENTS {
                let a = (ring * columns + segment) as u32;
                let b = a + 1;
                let c = a + columns as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let vertex_count = RINGS * columns;
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("reference ground vertices"),
            size: (vertex_count * size_of::<GroundVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("reference ground indices"),
            size: (indices.len() * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&index_buffer, 0, bytemuck::cast_slice(&indices));
        Self {
            pipeline,
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
            vertices: Vec::with_capacity(vertex_count),
        }
    }
}

impl GeometryPass for ReferenceGround {
    fn prepare(&mut self, gpu: &Gpu, view: &FrameView) {
        let eye = view.eye_ecef;
        let centre = from_ecef(eye.to_array());
        self.vertices.clear();
        for ring in 0..RINGS {
            let distance = if ring == 0 { 0.0 } else { FIRST_RING_M * RING_GROWTH.powi(ring as i32 - 1) };
            for segment in 0..=SEGMENTS {
                let bearing = segment as f64 / SEGMENTS as f64 * std::f64::consts::TAU;
                let [lat, lon] = destination(centre.lat, centre.lon, bearing, distance);
                let position = DVec3::from(to_ecef(lat, lon, 0.0)) - eye;
                let up = -DVec3::from(ned_basis(lat, lon)[2]);
                self.vertices.push(GroundVertex {
                    position: position.as_vec3().to_array(),
                    normal: up.as_vec3().to_array(),
                    albedo: albedo(lat, lon),
                });
            }
        }
        gpu.queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&self.vertices));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }

    fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }
}

/// Field-sized patches of grass and soil from a hash of a 1.5 arc-minute grid, about 2.8 km.
fn albedo(lat: f64, lon: f64) -> [f32; 3] {
    let cell = |angle: f64| (angle.to_degrees() * 40.0).floor() as i64;
    let mut hash = (cell(lat) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (cell(lon) as u64);
    hash ^= hash >> 31;
    hash = hash.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash ^= hash >> 29;
    let t = (hash % 1000) as f32 / 1000.0;
    std::array::from_fn(|i| GRASS[i] + (SOIL[i] - GRASS[i]) * t)
}
