//! The unpaved runways' pipelines and buffers: laid over the terrain's own ground in the G-buffer,
//! changing its albedo alone (turf.wgsl).

use vfs_render::{Gpu, Hot, Reloads, SNOW_MAP_WGSL, Shader, Source, VIEW_WGSL, depth_state, gbuffer_targets};

use crate::geometry::{Turf, TurfVertex};

const TURF_WGSL: Shader = vfs_render::shader!("turf.wgsl");

/// An airport's unpaved runways, uploaded.
pub(crate) struct TurfMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// The grass's indices come first, then the rest's.
    grass: u32,
    all: u32,
}

impl TurfMesh {
    pub(crate) fn new(gpu: &Gpu, turf: &Turf) -> Option<Self> {
        if turf.is_empty() {
            return None;
        }
        let buffer = |label, bytes: &[u8], usage| {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let indices = [turf.grass.as_slice(), &turf.bare].concat();
        Some(Self {
            vertices: buffer(
                "unpaved runway vertices",
                bytemuck::cast_slice(&turf.vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: buffer(
                "unpaved runway indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            grass: turf.grass.len() as u32,
            all: indices.len() as u32,
        })
    }

    pub(crate) fn from_buffers(vertices: wgpu::Buffer, indices: wgpu::Buffer, grass: u32, all: u32) -> Self {
        Self { vertices, indices, grass, all }
    }
}

struct Pipelines {
    grass: wgpu::RenderPipeline,
    bare: wgpu::RenderPipeline,
}

pub(crate) struct TurfPipelines(Hot<Pipelines>);

impl TurfPipelines {
    /// `layout` binds the view and the airport's uniform, as its pavement's does.
    pub(crate) fn new(gpu: &Gpu, layout: wgpu::PipelineLayout) -> Self {
        let sources: Vec<Source> = vec![VIEW_WGSL.into(), SNOW_MAP_WGSL.into(), TURF_WGSL.into()];
        Self(Hot::new(gpu, "unpaved runways", sources, move |gpu, source| {
            pipelines(&gpu.device, &layout, source)
        }))
    }

    pub(crate) fn refresh(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.0.refresh(gpu, reloads);
    }

    /// Draws `mesh`, group 1 already bound to the airport's uniform.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, mesh: &TurfMesh) {
        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (pipeline, range) in [(&self.0.grass, 0..mesh.grass), (&self.0.bare, mesh.grass..mesh.all)] {
            if !range.is_empty() {
                pass.set_pipeline(pipeline);
                pass.draw_indexed(range, 0, 0..1);
            }
        }
    }
}

/// The G-buffer's targets with only the albedo's color written, by `source` and `destination`.
fn albedo_targets(
    source: wgpu::BlendFactor,
    destination: wgpu::BlendFactor,
) -> [Option<wgpu::ColorTargetState>; 4] {
    let mut targets = gbuffer_targets();
    for (i, target) in targets.iter_mut().flatten().enumerate() {
        target.write_mask = if i == 0 { wgpu::ColorWrites::COLOR } else { wgpu::ColorWrites::empty() };
    }
    if let Some(albedo) = &mut targets[0] {
        let color = wgpu::BlendComponent {
            src_factor: source,
            dst_factor: destination,
            operation: wgpu::BlendOperation::Add,
        };
        albedo.blend = Some(wgpu::BlendState { color, alpha: wgpu::BlendComponent::REPLACE });
    }
    targets
}

fn pipelines(device: &wgpu::Device, layout: &wgpu::PipelineLayout, source: &str) -> Pipelines {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("unpaved runways"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = |label, fragment, targets: [Option<wgpu::ColorTargetState>; 4]| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_turf"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<TurfVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32, 2 => Float32x2, 3 => Float32x2
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            // As the pavement: in front of the terrain's drape of the same ground. The terrain's
            // own depth stays.
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                bias: wgpu::DepthBiasState { constant: 8, slope_scale: 0.0, clamp: 0.0 },
                ..depth_state()
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    use wgpu::BlendFactor::{Dst, OneMinusSrcAlpha, Src, SrcAlpha};
    Pipelines {
        // Twice source times destination.
        grass: pipeline("grass runways", "fs_grass", albedo_targets(Dst, Src)),
        bare: pipeline("bare runways", "fs_bare", albedo_targets(SrcAlpha, OneMinusSrcAlpha)),
    }
}
