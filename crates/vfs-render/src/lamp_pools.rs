//! Lamps that light the ground under them, as streetlamps and apron floodlights do, seen from
//! anywhere: the fixture as a sprite, and its light on the surfaces it reaches.
//!
//! A fixture's light goes mostly down. Its intensity towards a direction is a share of its peak
//! by the angle from straight down ([`lamp_spread`]), and its peak puts its lumens below the
//! horizontal ([`peak_candela`]). Its light falls on whatever surfaces the G-buffer holds within
//! its reach, each giving back its own albedo's share, diffusely: the ground, walls, an aircraft.
//! From above, most of a lit street or apron is that light on the ground.
//!
//! [`LAMP_POOLS_WGSL`] draws them: prepend [`crate::VIEW_WGSL`], [`crate::FOG_WGSL`] and
//! [`lamp_pool_constants`], then call `lamp_light_volume` and `lamp_sprite` from the pass's own
//! vertex entry points with each lamp's eye-relative foot and the local up. [`lamp_pipelines`]
//! makes the two pipelines: the light, in the lamp light pass
//! ([`crate::GeometryPass::draw_lamp_light`]), and the fixtures, in the transparent pass.

use std::sync::OnceLock;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::frame::{NITS_PER_UNIT, lamp_light_target, transparent_depth_state, transparent_target};
use crate::hot::Shader;
use crate::lamps::SPRITE_PROFILE;

/// WGSL for drawing [`PoolLamp`]s: `lamp_sprite` and `fs_lamp`, `lamp_light_volume` and
/// `fs_lamp_light`.
pub const LAMP_POOLS_WGSL: Shader = crate::shader!("shaders/lamp_pools.wgsl");

/// The light's spread, as a share of its peak intensity by the cosine `c` of its angle from
/// straight down: `LAMP_NADIR` straight down, rising to the peak by `LAMP_PEAK_DEG` from it, as a
/// street fixture throws its light along the road; falling to `LAMP_EDGE` at the horizontal; and
/// above it to `LAMP_EDGE * LAMP_UP` by `LAMP_UP_DEG` up, the glare a refractor or drop lens sends
/// up: about 3% of the light goes up, between modern full cut-off fixtures' none and older ones'
/// several percent. The shares are estimates, written into the shader too.
pub const LAMP_NADIR: f64 = 0.35;
pub const LAMP_PEAK_DEG: f64 = 65.0;
pub const LAMP_FALL_DEG: f64 = 70.0;
pub const LAMP_EDGE: f64 = 0.1;
pub const LAMP_UP: f64 = 0.1;
pub const LAMP_UP_DEG: f64 = 15.0;
/// A typical lit ground's reflectance, asphalt about 0.08, concrete about 0.25, grass and gardens
/// between, for the estimates here; the light itself takes each surface's albedo.
pub const GROUND_REFLECTANCE: f64 = 0.12;
/// A lamp's light reaches this many lamp heights from its foot, the last part fading out. At five
/// heights the ground gets about 1.4% of its illuminance under the lamp.
pub const POOL_REACH: f64 = 5.0;

/// One lamp as the shaders read it, an instance.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct PoolLamp {
    /// The ground under the fixture, metres in ECEF axes, relative to the pass's own origin.
    pub foot: [f32; 3],
    /// The fixture's height over it, metres.
    pub height: f32,
    /// Linear colour, a fraction of the intensity per channel.
    pub colour: [f32; 3],
    /// Peak intensity in frame units: candela over `NITS_PER_UNIT`.
    pub intensity: f32,
    /// The sine of the sun's elevation below which the lamp is lit.
    pub on_below: f32,
    /// The fixture's lens across, metres.
    pub lens: f32,
}

impl PoolLamp {
    /// A lamp at `foot`, `height` up, giving off `lumens` below the horizontal in `colour`, lit
    /// once the sun is lower than `on_below_deg`, its lens `lens` metres across.
    pub fn new(
        foot: [f32; 3],
        height: f32,
        colour: [f32; 3],
        lumens: f64,
        on_below_deg: f64,
        lens: f32,
    ) -> Self {
        Self {
            foot,
            height,
            colour,
            intensity: (peak_candela(lumens) / f64::from(NITS_PER_UNIT)) as f32,
            on_below: on_below_deg.to_radians().sin() as f32,
            lens,
        }
    }
}

impl PoolLamp {
    /// The light this lamp sends up, its foot at `origin` plus its own `foot`: see [`Uplight`].
    pub fn uplight(&self, origin: DVec3) -> Uplight {
        static PER_CANDELA: OnceLock<f64> = OnceLock::new();
        let per_candela = *PER_CANDELA.get_or_init(uplight_per_candela);
        let lumens = f64::from(self.intensity) * f64::from(NITS_PER_UNIT) * per_candela;
        Uplight {
            ecef: origin + Vec3::from_array(self.foot).as_dvec3(),
            lumens: self.colour.map(|c| (f64::from(c) * lumens) as f32),
            on_below: self.on_below,
        }
    }
}

/// The light a lamp sends up, which lights a cloud layer's base at night and, off it, the ground
/// round about: what its fixture sends above the horizontal, and `GROUND_REFLECTANCE` of what it
/// sends below, given back by the ground, as if all of it went up from its foot. For a street
/// fixture about 15% of its lumens: 3% straight up and 12% off the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Uplight {
    /// The lamp's foot, metres in ECEF.
    pub ecef: DVec3,
    /// The flux going up in each channel, lumens.
    pub lumens: [f32; 3],
    /// The sine of the sun's elevation below which the lamp is lit.
    pub on_below: f32,
}

/// The lumens a [`lamp_spread`] fixture sends up per candela of its peak: `2π ∫ I(c) dc` over the
/// directions above its horizontal, and `GROUND_REFLECTANCE` of that over those below.
fn uplight_per_candela() -> f64 {
    const STEPS: u32 = 512;
    let integral = |from: f64, to: f64| {
        let step = (to - from) / f64::from(STEPS);
        (0..STEPS).map(|i| lamp_spread(from + (f64::from(i) + 0.5) * step)).sum::<f64>() * step
    };
    std::f64::consts::TAU * (integral(-1.0, 0.0) + GROUND_REFLECTANCE * integral(0.0, 1.0))
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The lamp's intensity towards a direction whose angle from straight down has cosine `c`, as a
/// share of its peak. The shader's `lamp_spread` computes the same.
pub fn lamp_spread(c: f64) -> f64 {
    if c >= 0.0 {
        let rise = LAMP_NADIR + (1.0 - LAMP_NADIR) * smoothstep(1.0, LAMP_PEAK_DEG.to_radians().cos(), c);
        rise * (1.0 + (LAMP_EDGE - 1.0) * smoothstep(LAMP_FALL_DEG.to_radians().cos(), 0.0, c))
    } else {
        LAMP_EDGE * (1.0 + (LAMP_UP - 1.0) * smoothstep(0.0, -LAMP_UP_DEG.to_radians().sin(), c))
    }
}

/// The peak intensity, candela, of a fixture giving off `lumens` below the horizontal with
/// [`lamp_spread`]'s shape: the flux is `2π ∫ I(θ) sin θ dθ`, which is `2π ∫ I(c) dc` from
/// 0 to 1. The little it sends up is left out. The integral is worked out once: scenery places
/// thousands of lamps a tile.
pub fn peak_candela(lumens: f64) -> f64 {
    const STEPS: u32 = 512;
    static INTEGRAL: OnceLock<f64> = OnceLock::new();
    let integral = *INTEGRAL.get_or_init(|| {
        (0..STEPS).map(|i| lamp_spread((f64::from(i) + 0.5) / f64::from(STEPS))).sum::<f64>()
            / f64::from(STEPS)
    });
    lumens / (std::f64::consts::TAU * integral)
}

/// The constants [`LAMP_POOLS_WGSL`] reads, as WGSL, so the shader and these cannot differ.
pub fn lamp_pool_constants() -> String {
    [
        ("SPRITE_PROFILE", SPRITE_PROFILE),
        ("LAMP_NADIR", LAMP_NADIR as f32),
        ("LAMP_PEAK_DEG", LAMP_PEAK_DEG as f32),
        ("LAMP_FALL_DEG", LAMP_FALL_DEG as f32),
        ("LAMP_EDGE", LAMP_EDGE as f32),
        ("LAMP_UP", LAMP_UP as f32),
        ("LAMP_UP_DEG", LAMP_UP_DEG as f32),
        ("POOL_REACH", POOL_REACH as f32),
    ]
    .map(|(name, value)| format!("const {name}: f32 = {value:?};\n"))
    .concat()
}

/// The lamps' light on the surfaces they reach, and the fixtures, one [`PoolLamp`] an instance,
/// drawn with six vertices each. The light draws in the lamp light pass with `light_layout` (the
/// pass's groups 0 and 1, and [`crate::lamp_light_layout`] at 2), adding to the lit frame; the
/// fixtures in the transparent pass with `layout`, behind nearer surfaces. `light` and `sprite`
/// name the pass's vertex entry points in `module`, which call `lamp_light_volume` and
/// `lamp_sprite`.
pub fn lamp_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    light_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    light: &str,
    sprite: &str,
) -> [wgpu::RenderPipeline; 2] {
    let pipeline = |label: &str, layout: &wgpu::PipelineLayout, vertex: &str, fragment: &str, lit: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<PoolLamp>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32, 5 => Float32
                    ],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(if lit { lamp_light_target() } else { transparent_target() })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: (!lit).then(transparent_depth_state),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    [
        pipeline("lamp light", light_layout, light, "fs_lamp_light", true),
        pipeline("lamps", layout, sprite, "fs_lamp", false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamps_light_goes_down_and_its_lumens_are_kept() {
        // Straight down it gives LAMP_NADIR of its peak, its most about 65 degrees out, and the
        // spread runs on smoothly through the horizontal.
        assert!((lamp_spread(1.0) - 0.35).abs() < 1e-12);
        let peak = (0..=900)
            .map(|i| f64::from(i) / 10.0)
            .max_by(|a, b| lamp_spread(a.to_radians().cos()).total_cmp(&lamp_spread(b.to_radians().cos())))
            .unwrap();
        assert!((63.0..=70.0).contains(&peak), "brightest {peak} degrees out");
        assert!((lamp_spread(1e-9) - lamp_spread(-1e-9)).abs() < 1e-6);
        // Its peak intensity puts its lumens below the horizontal: 2π ∫ I(c) dc, finely.
        let lumens = 8000.0;
        let i = peak_candela(lumens);
        let below: f64 = (0..100_000).map(|k| lamp_spread((f64::from(k) + 0.5) / 1e5)).sum::<f64>() / 1e5;
        assert!((std::f64::consts::TAU * i * below - lumens).abs() < 1.0);
        // About 3% as much again goes up.
        let above: f64 = (0..100_000).map(|k| lamp_spread(-(f64::from(k) + 0.5) / 1e5)).sum::<f64>() / 1e5;
        let share = above / below;
        assert!((0.01..0.05).contains(&share), "{share:.3} of the light goes up");
        // A residential street under a lamp 8 m up: about 10 lux on the ground, and the pavement's
        // luminance about 0.4 cd/m², as street lighting practice has it.
        let lux = i * lamp_spread(1.0) / 64.0;
        let nits = GROUND_REFLECTANCE / std::f64::consts::PI * lux;
        assert!((5.0..20.0).contains(&lux) && (0.2..0.8).contains(&nits), "{lux:.1} lux, {nits:.2} nits");
    }

    /// A lamp sends up about 15% of its lumens, 3% from the fixture and 12% off the ground, from
    /// its foot, in its own colour.
    #[test]
    fn a_lamp_sends_up_a_seventh_of_its_light() {
        let lumens = 12_000.0;
        let lamp = PoolLamp::new([1.0, 2.0, 3.0], 9.0, [1.0, 0.6, 0.2], lumens, -3.0, 0.5);
        let up = lamp.uplight(DVec3::new(6.0e6, 0.0, 0.0));
        assert_eq!(up.ecef, DVec3::new(6.0e6 + 1.0, 2.0, 3.0));
        let share = f64::from(up.lumens[0]) / lumens;
        assert!((0.13..0.17).contains(&share), "{share:.3} of the light goes up");
        assert!((up.lumens[2] / up.lumens[0] - 0.2).abs() < 1e-6);
        assert_eq!(up.on_below, lamp.on_below);
    }

    /// Shader hot reload looks for the shader where it was embedded from.
    #[test]
    fn hot_reload_finds_the_shader_it_was_built_from() {
        assert_eq!(std::fs::read_to_string(LAMP_POOLS_WGSL.path).unwrap(), LAMP_POOLS_WGSL.text);
    }
}
