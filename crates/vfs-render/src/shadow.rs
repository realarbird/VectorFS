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

/// Where each terrain cascade ends, metres from the eye.
pub const CASCADE_SPLITS: [f32; 3] = [1_500.0, 8_000.0, 40_000.0];
pub const CASCADE_SIZE: u32 = 2048;
/// How far towards the sun a cascade reaches beyond its slice, for casters outside the view.
const CASCADE_REACH: f32 = 30_000.0;

/// One cascade's light view-projection for eye-relative positions, and its texel size in metres.
/// The slice of the view between `near` and `far` along `forward` (`half_diagonal` off axis at
/// the corners) is wrapped in a sphere, so the map doesn't change size as the view turns; its
/// centre snaps to whole texels along axes from the sun direction alone, in f64 ECEF.
/// `near` must be below `far`.
pub fn cascade(eye: DVec3, forward: Vec3, sun: Vec3, near: f32, far: f32, half_diagonal: f32) -> (Mat4, f32) {
    let t = half_diagonal.tan();
    // The smallest sphere through the slice's near and far corners: its centre sits on the view
    // axis, no farther than the far plane.
    let centre_along = (0.5 * (near + far) * (1.0 + t * t)).min(far);
    let enclosing = ((far - centre_along).powi(2) + (far * t).powi(2))
        .max((centre_along - near).powi(2) + (near * t).powi(2))
        .sqrt()
        .max(1.0);
    // Snapping moves the centre up to half a texel each way; a texel of margin keeps the slice on
    // the map.
    let radius = enclosing * (1.0 + 2.0 / CASCADE_SIZE as f32);
    let toward_sun = sun.normalize_or(Vec3::Z).as_dvec3();
    let helper = if toward_sun.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
    let right = helper.cross(toward_sun).normalize();
    let up = toward_sun.cross(right);
    let texel = 2.0 * f64::from(radius) / f64::from(CASCADE_SIZE);
    let centre_ecef = eye + forward.as_dvec3() * f64::from(centre_along);
    let snap = |axis: DVec3| (centre_ecef.dot(axis) / texel).round() * texel - centre_ecef.dot(axis);
    let centre = (centre_ecef + right * snap(right) + up * snap(up) - eye).as_vec3();
    let (toward_sun, up) = (toward_sun.as_vec3(), up.as_vec3());
    let back = radius + CASCADE_REACH;
    let view = look_to_mat4(centre + toward_sun * back, -toward_sun, up);
    let projection = orthographic(-radius, radius, -radius, radius, 0.0, back + radius);
    (projection * view, texel as f32)
}

/// The terrain's sun shadow: three cascades in one depth array, drawn by `draw_shadow` with
/// [`ShadowTarget::Terrain`].
pub(crate) struct CascadeShadow {
    pub layers: [wgpu::TextureView; 3],
    pub array: wgpu::TextureView,
    pub view_buffers: [wgpu::Buffer; 3],
    pub view_groups: [wgpu::BindGroup; 3],
}

impl CascadeShadow {
    pub fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terrain shadow cascades"),
            size: wgpu::Extent3d { width: CASCADE_SIZE, height: CASCADE_SIZE, depth_or_array_layers: 3 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let layer = |i: u32| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("terrain shadow cascade"),
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i,
                array_layer_count: Some(1),
                ..Default::default()
            })
        };
        let array = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("terrain shadow cascades"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let buffer = || {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain shadow cascade view"),
                size: std::mem::size_of::<ViewUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let view_buffers = [buffer(), buffer(), buffer()];
        let group = |buffer: &wgpu::Buffer| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain shadow cascade view"),
                layout: view_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            })
        };
        let view_groups = [group(&view_buffers[0]), group(&view_buffers[1]), group(&view_buffers[2])];
        Self { layers: [layer(0), layer(1), layer(2)], array, view_buffers, view_groups }
    }
}

/// Which shadow map a [`crate::GeometryPass::draw_shadow`] call draws into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadowTarget {
    /// The map around the aircraft, for the aircraft itself.
    Aircraft,
    /// Terrain cascade `n`, nearest first.
    Terrain(u32),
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

    /// The corners of the view slice from `near` to `far` along `forward`, `half_diagonal` off axis.
    fn slice_corners(forward: Vec3, near: f32, far: f32, half_diagonal: f32) -> Vec<Vec3> {
        let right = forward.cross(Vec3::Z).normalize();
        let up = right.cross(forward);
        let mut corners = Vec::new();
        for distance in [near, far] {
            let across = distance * half_diagonal.tan() / 2.0_f32.sqrt();
            for (x, y) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                corners.push(forward * distance + (right * x + up * y) * across);
            }
        }
        corners
    }

    #[test]
    fn every_cascade_holds_its_slice_and_the_casters_sunward_of_it() {
        let eye = focus().center_ecef;
        let sun = Vec3::new(0.3, -0.5, 0.25).normalize();
        let forward = Vec3::new(0.6, 0.8, -0.1).normalize();
        let half_diagonal = 0.65;
        let mut near = 0.0;
        for far in CASCADE_SPLITS {
            let (matrix, texel) = cascade(eye, forward, sun, near, far, half_diagonal);
            assert!(texel > 0.0 && texel < 2.0 * far / CASCADE_SIZE as f32 * 1.5, "texel {texel} for {far}");
            for corner in slice_corners(forward, near, far, half_diagonal) {
                let ndc = matrix.project_point3(corner);
                assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0, "{far}: {corner} lands off the map at {ndc}");
                assert!(ndc.z > 0.0 && ndc.z < 1.0, "{far}: {corner} is outside the depth range at {ndc}");
                // A ridge between the corner and the sun, up to the reach, still writes depth, and nearer
                // the sun is shallower.
                let caster = matrix.project_point3(corner + sun * (CASCADE_REACH * 0.95));
                assert!(caster.z > 0.0 && caster.z < ndc.z, "{far}: caster at {caster} vs {ndc}");
            }
            near = far;
        }
    }

    #[test]
    fn a_cascade_moves_in_whole_texels_as_the_eye_flies() {
        let start = focus().center_ecef;
        let sun = Vec3::new(0.3, -0.5, 0.25).normalize();
        let forward = Vec3::new(0.6, 0.8, -0.1).normalize();
        let ground = start + DVec3::new(2_100.0, 3_300.0, -400.0);
        let texel_offset = |eye: DVec3| {
            let (matrix, _) = cascade(eye, forward, sun, CASCADE_SPLITS[0], CASCADE_SPLITS[1], 0.65);
            let ndc = matrix.project_point3((ground - eye).as_vec3());
            (ndc.truncate() * CASCADE_SIZE as f32 / 2.0).to_array()
        };
        let before = texel_offset(start);
        for step in
            [DVec3::new(0.37, -1.9, 0.2), DVec3::new(41.3, 12.8, -7.1), DVec3::new(-260.2, 515.9, 33.3)]
        {
            let after = texel_offset(start + step);
            for (a, b) in before.iter().zip(after) {
                let drift = (a - b) - (a - b).round();
                assert!(drift.abs() < 0.02, "a {step} move shifts the ground {drift} of a texel");
            }
        }
    }

    /// Every receiver in view lands on the map of the cascade the resolve picks for it, the way
    /// `terrain_visibility` in lighting.wgsl picks: by depth along the view axis (clip w), lifted a
    /// texel and a half off its surface. Picking by radial distance instead misses near each split
    /// in narrower views, where a point's radius has passed the split while its depth is still
    /// inside the nearer slice, off the farther cascade's map.
    #[test]
    fn the_cascade_picked_by_view_depth_always_holds_the_receiver() {
        use glam::camera::rh::{proj::directx::perspective_infinite_reverse, view::look_to_mat4};
        let eye = focus().center_ecef;
        let sun = Vec3::new(0.3, -0.5, 0.25).normalize();
        let forward = Vec3::new(0.6, 0.8, -0.1).normalize();
        let up_hint = Vec3::Z;
        let right = forward.cross(up_hint).normalize();
        let up = right.cross(forward);
        let pick = |metric: f32| CASCADE_SPLITS.iter().position(|split| metric < *split);
        let (mut receivers, mut radial_misses) = (0, 0);
        for (fov_degrees, aspect) in [(60.0f32, 16.0 / 9.0f32), (45.0, 1.0), (30.0, 2.0), (25.0, 16.0 / 9.0)]
        {
            let fov_y = fov_degrees.to_radians();
            let half_diagonal = ((fov_y * 0.5).tan() * (1.0 + aspect * aspect).sqrt()).atan();
            let view_proj =
                perspective_infinite_reverse(fov_y, aspect, 0.5) * look_to_mat4(Vec3::ZERO, forward, up);
            let fitted: [(Mat4, f32); 3] = std::array::from_fn(|i| {
                let near = if i == 0 { 0.5 } else { CASCADE_SPLITS[i - 1] };
                cascade(eye, forward, sun, near, CASCADE_SPLITS[i], half_diagonal)
            });
            let on_map = |index: usize, world: Vec3| {
                let lifted = world + up_hint * (1.5 * fitted[index].1);
                let ndc = fitted[index].0.project_point3(lifted);
                ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0 && ndc.z > 0.0 && ndc.z < 1.0
            };
            for split in &CASCADE_SPLITS[..2] {
                // Depths either side of each split, and directions across the whole screen.
                for depth in [0.8, 0.88, 0.94, 0.97, 0.995, 1.005, 1.03].map(|f| split * f) {
                    for sx in [-0.99f32, -0.6, 0.0, 0.6, 0.99] {
                        for sy in [-0.99f32, -0.5, 0.0, 0.5, 0.99] {
                            let tan_y = (fov_y * 0.5).tan();
                            let world = (forward + right * (sx * tan_y * aspect) + up * (sy * tan_y)) * depth;
                            let clip = view_proj * world.extend(1.0);
                            assert!((clip.w - depth).abs() < 0.01 * depth, "clip w is the view depth");
                            receivers += 1;
                            let index = pick(clip.w).expect("inside the last split");
                            assert!(
                                on_map(index, world),
                                "{fov_degrees} deg: depth {depth} at ({sx}, {sy}) is off cascade {index}"
                            );
                            if let Some(radial) = pick(world.length())
                                && !on_map(radial, world)
                            {
                                radial_misses += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(receivers > 1_000);
        assert!(radial_misses > 0, "the radial counterfactual should miss near the splits");
        eprintln!("{receivers} receivers held; radial selection would have missed {radial_misses}");
    }
}
