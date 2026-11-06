//! The aircraft's sun shadow: one orthographic depth map around the aircraft, drawn by every
//! geometry pass that casts (`GeometryPass::draw_shadow`) and sampled by the resolve.
//!
//! The map follows the aircraft rather than the eye, so it covers the cockpit and the ground
//! under the aircraft at the same resolution from any camera. Its centre snaps to whole texels
//! along fixed axes so the shadow edge doesn't crawl as the aircraft moves.

use glam::camera::rh::{proj::directx::orthographic, view::look_to_mat4};
use glam::{DVec3, Mat4, Vec3};

use crate::frame::ViewUniform;
use crate::gpu::Gpu;

pub const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const SHADOW_SIZE: u32 = 2048;

/// What the shadow map covers: a sphere around the aircraft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowFocus {
    pub center_ecef: DVec3,
    /// Metres; the map spans twice this across.
    pub radius: f32,
}

pub(crate) struct AircraftShadow {
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pub view_buffer: wgpu::Buffer,
    pub view_group: wgpu::BindGroup,
}

impl AircraftShadow {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aircraft shadow"),
            size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aircraft shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let view_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aircraft shadow view"),
            size: std::mem::size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aircraft shadow view"),
            layout: view_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: view_buffer.as_entire_binding() }],
        });
        Self { view, sampler, view_buffer, view_group }
    }

    /// The light's view-projection for this frame, for positions relative to `eye`, and the
    /// world size of one texel.
    pub fn place(eye: DVec3, sun: Vec3, focus: ShadowFocus) -> (Mat4, f32) {
        let toward_sun = sun.normalize_or(Vec3::Z).as_dvec3();
        // Fixed axes across the map, from the sun direction alone.
        let helper = if toward_sun.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
        let right = helper.cross(toward_sun).normalize();
        let up = toward_sun.cross(right);
        let radius = f64::from(focus.radius.max(1.0));
        let texel = 2.0 * radius / f64::from(SHADOW_SIZE);
        // Snap the centre to whole texels along the map's axes, in f64 ECEF.
        let snap =
            |axis: DVec3| (focus.center_ecef.dot(axis) / texel).round() * texel - focus.center_ecef.dot(axis);
        let center = focus.center_ecef + right * snap(right) + up * snap(up) - eye;
        let center = center.as_vec3();
        let (toward_sun, up) = (toward_sun.as_vec3(), up.as_vec3());
        let radius = radius as f32;
        let from = center + toward_sun * (2.0 * radius);
        let view = look_to_mat4(from, -toward_sun, up);
        let projection = orthographic(-radius, radius, -radius, radius, 0.0, 4.0 * radius);
        (projection * view, texel as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn focus() -> ShadowFocus {
        ShadowFocus { center_ecef: DVec3::new(-1_500_000.0, -4_300_000.0, 4_400_000.0), radius: 8.0 }
    }

    #[test]
    fn the_focus_lands_mid_map_and_points_along_the_sun_ray_share_a_texel() {
        let eye = focus().center_ecef + DVec3::new(3.0, -2.0, 1.0);
        let sun = Vec3::new(0.3, -0.5, 0.8).normalize();
        let (matrix, texel) = AircraftShadow::place(eye, sun, focus());
        assert!((texel - 16.0 / SHADOW_SIZE as f32).abs() < 1e-6);
        let centre = (focus().center_ecef - eye).as_vec3();
        let ndc = matrix.project_point3(centre);
        assert!(ndc.x.abs() < 2.0 / SHADOW_SIZE as f32 && ndc.y.abs() < 2.0 / SHADOW_SIZE as f32, "{ndc}");
        assert!((ndc.z - 0.5).abs() < 0.01, "the focus sits mid-depth: {ndc}");
        let below = matrix.project_point3(centre - sun * 5.0);
        assert!((below.x - ndc.x).abs() < 1e-4 && (below.y - ndc.y).abs() < 1e-4);
        assert!(below.z > ndc.z, "farther from the sun is deeper");
    }

    #[test]
    fn the_map_moves_in_whole_texels() {
        let sun = Vec3::new(0.3, -0.5, 0.8).normalize();
        let eye = focus().center_ecef;
        let (a, texel) = AircraftShadow::place(eye, sun, focus());
        // A move along the sun ray, or a small fraction of a texel across it, keeps the map still.
        let along = ShadowFocus { center_ecef: focus().center_ecef + sun.as_dvec3() * 3.0, ..focus() };
        let (b, _) = AircraftShadow::place(eye, sun, along);
        let probe = Vec3::new(1.0, 2.0, -0.5);
        let shift = (a.project_point3(probe) - b.project_point3(probe)).truncate().length();
        assert!(shift < 1e-5, "along the ray: {shift}");
        let across = sun.cross(Vec3::Z).normalize().as_dvec3() * f64::from(texel) * 0.2;
        let nudged = ShadowFocus { center_ecef: focus().center_ecef + across, ..focus() };
        let (c, _) = AircraftShadow::place(eye, sun, nudged);
        let shift = (a.project_point3(probe) - c.project_point3(probe)).truncate().length()
            * SHADOW_SIZE as f32
            / 2.0;
        assert!(
            shift < 1e-3 || (shift - 1.0).abs() < 1e-3,
            "a fifth of a texel moves the map by {shift} texels"
        );
    }
}
