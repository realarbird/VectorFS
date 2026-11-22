//! Rain and snow (`shaders/precipitation.wgsl`): drops or flakes in a box around the eye, fixed
//! in the air, falling through it and carried by the surface wind, each drawn as the streak it
//! makes over a short exposure as it falls and the eye moves past.
//!
//! Drawn after the temporal pass, into the frame the post chain reads, at the output's size. A
//! streak lies somewhere new each frame and carries no motion of its own, so blended into the
//! temporal history it would keep only the history's share of each frame, a tenth or so: rain
//! would all but vanish. Past the temporal pass there is no depth buffer at the output's size, so
//! each drop tests itself against the scene's depth at the render size.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3};

use crate::atmosphere::{
    ATMOSPHERE, Atmosphere, bind_group, linear_sampler, sampler_entry, texture_entry, uniform_entry,
};
use crate::clouds::{CLOUD_SHADOW, CloudShadowMap, HAZE_LIGHT};
use crate::frame::{FOG_WGSL, Targets, VIEW_WGSL, transparent_target};
use crate::gpu::Gpu;
use crate::hot::{Hot, Reloads, Shader, Source};
use crate::timing::Timer;

const SHADER: Shader = crate::shader!("shaders/precipitation.wgsl");
/// The box, metres a side. Drops nearer its edge fade out.
const BOX_M: f64 = 30.0;
/// The eye's speed past which a jump between frames is a move, not motion (a restart or a new
/// view), m/s.
const FASTEST_MPS: f64 = 300.0;
/// The longest step the fall is advanced by at once, seconds: a stall or a pause doesn't throw
/// every drop across the box.
const LONGEST_STEP_S: f64 = 0.25;

/// What falls.
#[derive(Clone, Copy, Debug)]
struct Kind {
    /// How fast it falls through the air, m/s.
    fall_mps: f64,
    /// How big one is across, metres.
    size_m: f32,
    /// How much of what is behind it over its own width it hides, and so how much of its own
    /// light shows.
    opacity: f32,
    /// Single-scattering albedo, against the light at the eye (compare `FOG_ALBEDO` = 0.9).
    glow: f32,
    /// Forward-scattering asymmetry (Henyey-Greenstein g) on direct sunlight.
    forward: f32,
    /// Diffuse backscatter added to direct sunlight when front-lit, fading to 0 when backlit.
    back: f32,
    /// How many there are at the heaviest.
    most: u32,
    /// How long the eye sees one move for one streak, seconds.
    exposure_s: f64,
}

/// Raindrops a millimetre or two across at terminal speed. They refract and diffract the light
/// around them strongly forward into the eye, with some back-refraction when front-lit. Narrower
/// than a pixel, a streak is drawn wider with as much less opacity, but never under the shader's
/// `MIN_COVERAGE`: at a drop's true share of the exposure rain would hardly show at all. A look,
/// not an energy balance. Streaks over about a frame at 30 Hz.
const RAIN: Kind = Kind {
    fall_mps: 7.0,
    size_m: 0.002,
    opacity: 0.6,
    glow: 1.0,
    forward: 0.55,
    back: 0.35,
    most: 12_000,
    exposure_s: 1.0 / 30.0,
};
/// Snowflakes, aggregates of crystals a centimetre or so across in heavy snow, drifting down at
/// about a metre a second: nearly opaque and nearly pure-white ice (`glow` 0.98, brighter than
/// haze's 0.90), throwing direct sunlight both forward through their thin branches when backlit
/// and diffusely back when front-lit. The eye follows a slow flake and sees a flake, not the
/// streak a camera would, so it is drawn over a shorter exposure.
const SNOW: Kind = Kind {
    fall_mps: 1.0,
    size_m: 0.01,
    opacity: 0.9,
    glow: 0.98,
    forward: 0.55,
    back: 0.50,
    most: 12_000,
    exposure_s: 1.0 / 120.0,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    clip: [[f32; 4]; 4],
    offset: [f32; 4],
    streak: [f32; 4],
    down: [f32; 4],
    output: [f32; 4],
    look: [f32; 4],
}

/// How far a drop moves relative to the eye over `exposure_s`, ECEF axes: its own motion through
/// the world (`velocity`) less the eye's. A jump faster than `FASTEST_MPS` counts as none.
pub(crate) fn streak(velocity: DVec3, eye_velocity: DVec3, exposure_s: f64) -> DVec3 {
    let eye = if eye_velocity.length() > FASTEST_MPS { DVec3::ZERO } else { eye_velocity };
    (velocity - eye) * exposure_s
}

/// What one frame's drops are drawn from.
pub(crate) struct PrecipitationView {
    pub eye_ecef: DVec3,
    /// m/s, ECEF axes.
    pub eye_velocity: DVec3,
    /// Down at the eye, ECEF axes.
    pub down: Vec3,
    /// The surface wind, m/s, ECEF axes: what carries the drops sideways.
    pub wind: Vec3,
    /// Seconds since the last frame.
    pub dt: f32,
    /// Eye-relative world position to clip space, without the temporal jitter: the drops are
    /// drawn after the jitter has been resolved away.
    pub clip: Mat4,
    /// The output's size, pixels, which the drops are drawn at.
    pub output: (u32, u32),
    /// The vertical field of view, radians.
    pub fov_y: f32,
}

/// One kind of precipitation: how hard it falls and where its drops have got to.
struct Falling {
    kind: Kind,
    /// 0 (none, the default) to 1 (the heaviest).
    intensity: f32,
    /// How far the drops have moved through the world since the start, wrapped to the box,
    /// metres, ECEF axes.
    moved: DVec3,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Falling {
    fn new(gpu: &Gpu, kind: Kind, layout: &wgpu::BindGroupLayout, targets: &Targets) -> Self {
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("precipitation"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = group(gpu, layout, &uniform, targets);
        Self { kind, intensity: 0.0, moved: DVec3::ZERO, uniform, group }
    }

    fn count(&self) -> u32 {
        (self.intensity.clamp(0.0, 1.0) * self.kind.most as f32) as u32
    }

    /// The drops' motion through the world, m/s: their fall and the wind's.
    fn velocity(&self, down: Vec3, wind: Vec3) -> DVec3 {
        down.as_dvec3() * self.kind.fall_mps + wind.as_dvec3()
    }

    fn prepare(&mut self, gpu: &Gpu, frame: &PrecipitationView, targets: &Targets) {
        let velocity = self.velocity(frame.down, frame.wind);
        let dt = if frame.dt.is_finite() { f64::from(frame.dt).clamp(0.0, LONGEST_STEP_S) } else { 0.0 };
        self.moved = advance(self.moved, velocity, dt);
        if self.count() == 0 {
            return;
        }
        let (width, height) = frame.output;
        let per_pixel = 2.0 * (frame.fov_y * 0.5).tan() / height.max(1) as f32;
        let offset = (frame.eye_ecef - self.moved).map(|c| c.rem_euclid(BOX_M));
        let uniform = Uniform {
            clip: frame.clip.to_cols_array_2d(),
            offset: offset.as_vec3().extend(0.0).to_array(),
            streak: streak(velocity, frame.eye_velocity, self.kind.exposure_s)
                .as_vec3()
                .extend(self.kind.size_m)
                .to_array(),
            down: frame.down.extend(per_pixel).to_array(),
            output: [
                width as f32,
                height as f32,
                targets.width as f32 / width.max(1) as f32,
                targets.height as f32 / height.max(1) as f32,
            ],
            look: [self.kind.opacity, self.kind.glow, self.kind.forward, self.kind.back],
        };
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }
}

/// Where drops that had moved `moved` have got to after `dt` seconds at `velocity`, wrapped to
/// the box, so the sum stays small and exact however long the flight.
fn advance(moved: DVec3, velocity: DVec3, dt: f64) -> DVec3 {
    (moved + velocity * dt).map(|c| c.rem_euclid(BOX_M))
}

pub(crate) struct Precipitation {
    pipeline: Hot<wgpu::RenderPipeline>,
    layout: wgpu::BindGroupLayout,
    light: wgpu::BindGroup,
    rain: Falling,
    snow: Falling,
}

impl Precipitation {
    pub fn new(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        targets: &Targets,
        atmosphere: &Atmosphere,
        cloud_shadow: &CloudShadowMap,
    ) -> Self {
        let device = &gpu.device;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("precipitation"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: fragment,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let light_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("precipitation light"),
            entries: &[
                texture_entry(0, fragment),
                sampler_entry(1, fragment),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: fragment,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                uniform_entry(3, fragment),
                texture_entry(4, fragment),
                sampler_entry(5, fragment),
                texture_entry(6, fragment),
            ],
        });
        let lut_sampler = linear_sampler(gpu, wgpu::AddressMode::ClampToEdge);
        let light = bind_group(
            gpu,
            &light_layout,
            &[
                wgpu::BindingResource::TextureView(&atmosphere.transmittance),
                wgpu::BindingResource::Sampler(&lut_sampler),
                atmosphere.irradiance.as_entire_binding(),
                cloud_shadow.uniform.as_entire_binding(),
                wgpu::BindingResource::TextureView(&cloud_shadow.view),
                wgpu::BindingResource::Sampler(&cloud_shadow.sampler),
                wgpu::BindingResource::TextureView(&cloud_shadow.glow_view),
            ],
        );
        let rain = Falling::new(gpu, RAIN, &layout, targets);
        let snow = Falling::new(gpu, SNOW, &layout, targets);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("precipitation"),
            bind_group_layouts: &[Some(view_layout), Some(&layout), Some(&light_layout)],
            immediate_size: 0,
        });
        let constants = format!("const BOX_M: f32 = {BOX_M:?};\n");
        let sources: Vec<Source> = vec![
            ATMOSPHERE.into(),
            VIEW_WGSL.into(),
            FOG_WGSL.into(),
            CLOUD_SHADOW.into(),
            HAZE_LIGHT.into(),
            constants.into(),
            SHADER.into(),
        ];
        let pipeline = Hot::new(gpu, "precipitation", sources, move |gpu, source| {
            let device = &gpu.device;
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("precipitation"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("precipitation"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_drop"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_drop"),
                    compilation_options: Default::default(),
                    targets: &[Some(transparent_target())],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        Self { pipeline, layout, light, rain, snow }
    }

    pub fn reload(&mut self, gpu: &Gpu, reloads: &mut Reloads) {
        self.pipeline.refresh(gpu, reloads);
    }

    /// New targets: the drops test against their depth.
    pub fn resize(&mut self, gpu: &Gpu, targets: &Targets) {
        for falling in [&mut self.rain, &mut self.snow] {
            falling.group = group(gpu, &self.layout, &falling.uniform, targets);
        }
    }

    pub fn rain(&self) -> f32 {
        self.rain.intensity
    }

    pub fn snow(&self) -> f32 {
        self.snow.intensity
    }

    pub fn set_rain(&mut self, intensity: f32) {
        self.rain.intensity = intensity;
    }

    pub fn set_snow(&mut self, intensity: f32) {
        self.snow.intensity = intensity;
    }

    /// Moves the drops on by the frame's time and writes what this frame draws.
    pub fn prepare(&mut self, gpu: &Gpu, frame: &PrecipitationView, targets: &Targets) {
        self.rain.prepare(gpu, frame, targets);
        self.snow.prepare(gpu, frame, targets);
    }

    /// Draws the drops over `target`, the resolved frame at the output's size; nothing, not even
    /// a pass, when nothing falls.
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        view_group: &wgpu::BindGroup,
        timer: &mut Timer,
    ) {
        if self.rain.count() == 0 && self.snow.count() == 0 {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("precipitation"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            timestamp_writes: timer.render("precipitation"),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, view_group, &[]);
        pass.set_bind_group(2, &self.light, &[]);
        for falling in [&self.rain, &self.snow] {
            let count = falling.count();
            if count > 0 {
                pass.set_bind_group(1, &falling.group, &[]);
                pass.draw(0..6, 0..count);
            }
        }
    }
}

fn group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    targets: &Targets,
) -> wgpu::BindGroup {
    bind_group(
        gpu,
        layout,
        &[uniform.as_entire_binding(), wgpu::BindingResource::TextureView(&targets.depth)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drop falls straight down past a still eye, short; past an eye flying at 60 m/s it streaks
    /// back the way the eye came, two metres over the exposure; a jump between frames is ignored.
    #[test]
    fn streaks_follow_the_fall_and_the_eye() {
        let down = DVec3::new(0.0, 0.0, -1.0);
        let fall = down * RAIN.fall_mps;
        let still = streak(fall, DVec3::ZERO, RAIN.exposure_s);
        assert!((still - down * (7.0 / 30.0)).length() < 1e-9);
        let flying = streak(fall, DVec3::new(60.0, 0.0, 0.0), RAIN.exposure_s);
        assert!((flying.x + 2.0).abs() < 1e-9 && (flying.z + 7.0 / 30.0).abs() < 1e-9, "{flying}");
        assert_eq!(streak(fall, DVec3::new(5_000.0, 0.0, 0.0), RAIN.exposure_s), still);
    }

    /// Snow in a 10 m/s wind is carried ten times as far sideways as it falls; rain in the same
    /// wind slants, but falls faster than it drifts.
    #[test]
    fn the_wind_carries_snow_more_than_rain() {
        let down = Vec3::new(0.0, 0.0, -1.0);
        let wind = Vec3::new(10.0, 0.0, 0.0);
        let slant = |kind: Kind| {
            let velocity = down.as_dvec3() * kind.fall_mps + wind.as_dvec3();
            velocity.x / -velocity.z
        };
        assert!((slant(SNOW) - 10.0).abs() < 1e-9);
        assert!(slant(RAIN) < 1.5);
    }

    /// The drops' travel wraps to the box, however long they fall, and is the same whether
    /// advanced in one step or many.
    #[test]
    fn the_fall_wraps_to_the_box() {
        let velocity = DVec3::new(3.0, -1.0, -7.0);
        let mut moved = DVec3::ZERO;
        for _ in 0..36_000 {
            moved = advance(moved, velocity, 1.0 / 60.0);
        }
        assert!(moved.min_element() >= 0.0 && moved.max_element() < BOX_M, "{moved}");
        let once = advance(DVec3::ZERO, velocity, 600.0);
        let gap = (moved - once).map(|c| {
            let c = c.rem_euclid(BOX_M);
            c.min(BOX_M - c)
        });
        assert!(gap.max_element() < 1e-6, "{moved} against {once}");
    }
}
