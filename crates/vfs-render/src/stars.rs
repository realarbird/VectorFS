//! The night sky's stars (`shaders/stars.wgsl`): the 5 080 stars to magnitude 6 of the Yale
//! Bright Star Catalogue (`data/stars.csv`), each a two-pixel sprite giving off its illuminance at
//! the eye, turned with the Earth by the sidereal angle the app sets. They are drawn after the
//! resolve where nothing nearer was, so the clouds lie over them; by day the sky outshines them.

use bytemuck::{Pod, Zeroable};

use crate::atmosphere::{ATMOSPHERE, Atmosphere, bind_group, texture_entry, uniform_entry};
use crate::frame::{DEPTH_FORMAT, FOG_WGSL, NITS_PER_UNIT, Targets, VIEW_WGSL};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::renderer::HDR_FORMAT;
use crate::timing::Timer;

const STARS: Shader = crate::shader!("shaders/stars.wgsl");
const CATALOGUE: &str = include_str!("../data/stars.csv");
/// The integral of the sprite profile `smoothstep(1, 0, r)^2` over its square, as in the airport's
/// lights: a sprite of half-width `h` whose centre has radiance `p` gives off `p * this * h^2`.
const SPRITE_PROFILE: f32 = 6.0 * std::f32::consts::PI / 35.0;
/// A star of visual magnitude 0 gives this illuminance outside the atmosphere, lux.
const LUX_AT_MAGNITUDE_ZERO: f64 = 2.54e-6;

/// One star for the GPU: towards it in J2000 equatorial axes, and its illuminance outside the
/// atmosphere in frame units, coloured.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Star {
    pub direction: [f32; 3],
    pub light: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    turn: [f32; 4],
}

/// A star's colour from its B-V colour index, linear RGB of unit luminance: blue-white hot stars
/// to orange-red cool ones, by a table read off blackbody colours at the temperatures B-V gives.
fn colour(bv: f64) -> [f64; 3] {
    const TABLE: [(f64, [f64; 3]); 5] = [
        (-0.4, [0.62, 0.72, 1.0]),
        (0.0, [0.80, 0.86, 1.0]),
        (0.6, [1.0, 0.96, 0.90]),
        (1.2, [1.0, 0.82, 0.62]),
        (2.0, [1.0, 0.65, 0.38]),
    ];
    let bv = bv.clamp(TABLE[0].0, TABLE[TABLE.len() - 1].0);
    let i = TABLE.windows(2).position(|w| bv <= w[1].0).unwrap_or(TABLE.len() - 2);
    let ((a, ca), (b, cb)) = (TABLE[i], TABLE[i + 1]);
    let t = (bv - a) / (b - a);
    let rgb: [f64; 3] = std::array::from_fn(|k| ca[k] + (cb[k] - ca[k]) * t);
    let luminance = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    rgb.map(|c| c / luminance)
}

/// The catalogue's stars: right ascension and declination (J2000, degrees), V magnitude and B-V.
pub(crate) fn catalogue() -> Vec<Star> {
    CATALOGUE
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .filter_map(|line| {
            let fields: Vec<f64> =
                line.split(',').skip(1).map(|f| f.trim().parse().ok()).collect::<Option<_>>()?;
            let [ra, dec, magnitude, bv] = fields.as_slice().try_into().ok()?;
            let (ra, dec) = (f64::to_radians(ra), f64::to_radians(dec));
            let lux = LUX_AT_MAGNITUDE_ZERO * 10f64.powf(-0.4 * magnitude);
            let units = lux / f64::from(NITS_PER_UNIT);
            Some(Star {
                direction: [dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin()].map(|c| c as f32),
                light: colour(bv).map(|c| (c * units) as f32),
            })
        })
        .collect()
}

pub(crate) struct Stars {
    pipeline: Hot<wgpu::RenderPipeline>,
    stars: wgpu::Buffer,
    count: u32,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Stars {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout, atmosphere: &Atmosphere) -> Self {
        let device = &gpu.device;
        let catalogue = catalogue();
        let stars = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stars"),
            size: (catalogue.len() * size_of::<Star>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&stars, 0, bytemuck::cast_slice(&catalogue));
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stars"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stars"),
            entries: &[
                uniform_entry(0, both),
                texture_entry(1, both),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: both,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("stars"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = bind_group(
            gpu,
            &layout,
            &[
                uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                wgpu::BindingResource::Sampler(&sampler),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stars"),
            bind_group_layouts: &[Some(view_layout), Some(&layout)],
            immediate_size: 0,
        });
        let profile = format!("const SPRITE_PROFILE: f32 = {SPRITE_PROFILE:?};\n");
        let sources: Vec<Source> =
            vec![ATMOSPHERE.into(), VIEW_WGSL.into(), FOG_WGSL.into(), profile.into(), STARS.into()];
        let pipeline = Hot::new(gpu, "stars", sources, move |gpu, source| {
            let device = &gpu.device;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("stars"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("stars"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_star"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Star>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_star"),
                    compilation_options: Default::default(),
                    // Added to the frame: light, and nothing taken from behind.
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent::OVER,
                        }),
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                // Only where nothing was drawn: the sky's depth is 0, as a star's is.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        Self { pipeline, stars, count: catalogue.len() as u32, uniform, group }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }

    /// Adds the stars to `targets.hdr` where the sky shows. `sidereal` is the Earth's turn from
    /// the stars in radians (Greenwich sidereal time) and `per_pixel` one pixel's angle.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        view_group: &wgpu::BindGroup,
        sidereal: f64,
        per_pixel: f32,
        timer: &mut Timer,
    ) {
        let angle = sidereal.rem_euclid(std::f64::consts::TAU);
        let uniform = Uniform { turn: [angle.cos() as f32, angle.sin() as f32, per_pixel, 0.0] };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stars"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.hdr,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: timer.render("stars"),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, view_group, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, self.stars.slice(..));
        pass.draw(0..6, 0..self.count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The catalogue reads in full, its brightest star is Sirius where it should be, and its
    /// light is a magnitude's worth: Sirius (-1.46) gives about 9.7e-6 lux.
    #[test]
    fn the_catalogue_reads_with_sirius_first() {
        let stars = catalogue();
        assert_eq!(stars.len(), 5080);
        let sirius = stars[0];
        let ra = f64::from(sirius.direction[1]).atan2(f64::from(sirius.direction[0])).to_degrees();
        let dec = f64::from(sirius.direction[2]).asin().to_degrees();
        assert!((ra - 101.287).abs() < 0.01 && (dec + 16.716).abs() < 0.01, "{ra} {dec}");
        let luminance = 0.2126 * sirius.light[0] + 0.7152 * sirius.light[1] + 0.0722 * sirius.light[2];
        let lux = f64::from(luminance) * f64::from(NITS_PER_UNIT);
        assert!((lux / 9.73e-6 - 1.0).abs() < 0.01, "{lux}");
        // Brightest first.
        let lum = |s: &Star| 0.2126 * s.light[0] + 0.7152 * s.light[1] + 0.0722 * s.light[2];
        assert!(stars.windows(2).all(|w| lum(&w[0]) >= lum(&w[1]) * 0.999));
    }

    /// Hot stars are blue-white, cool ones orange, all of unit luminance.
    #[test]
    fn colour_follows_b_minus_v() {
        let [r, _, b] = colour(-0.3);
        assert!(b > r);
        let [r, _, b] = colour(1.6);
        assert!(r > b);
        for bv in [-0.4, 0.0, 0.65, 1.0, 2.0] {
            let c = colour(bv);
            assert!((0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] - 1.0).abs() < 1e-9);
        }
    }
}
