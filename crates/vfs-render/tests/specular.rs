//! Specular reflection in the resolve, asked for through the G-buffer's emissive alpha: a surface
//! that asks for it glints looking towards a low sun and mirrors a little sky looking away. The
//! plate is at sea level, on the atmosphere's ground sphere, where a reflected ray must still
//! find the sky.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{
    Capture, Exposure, FrameInputs, FrameView, GeometryPass, VIEW_WGSL, depth_state, gbuffer_targets,
};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 96;

/// A flat grey square of ground, 4 km a side, around a fixed point, asking for `strength`
/// specular reflection at `roughness`.
struct Plate {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    centre: DVec3,
    up: DVec3,
    east: DVec3,
    north: DVec3,
}

impl Plate {
    fn new(
        gpu: &vfs_render::Gpu,
        layout: &wgpu::BindGroupLayout,
        strength: f32,
        roughness: f32,
        centre: DVec3,
    ) -> Self {
        let source = format!(
            "{}
@group(0) @binding(0) var<uniform> view: View;
struct Varyings {{ @builtin(position) clip: vec4f, @location(0) normal: vec3f }}
struct GBuffer {{
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}}
@vertex
fn vs_main(@location(0) position: vec3f, @location(1) normal: vec3f) -> Varyings {{
    return Varyings(view.view_proj * vec4f(position, 1.0), normal);
}}
@fragment
fn fs_main(in: Varyings) -> GBuffer {{
    return GBuffer(vec4f(0.2, 0.2, 0.2, 1.0), vec4f(normalize(in.normal), {roughness:?}), vec2f(0.0), vec4f(0.0, 0.0, 0.0, {strength:?}));
}}",
            VIEW_WGSL.text
        );
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plate"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("plate"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("plate"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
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
        });
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("plate"),
            size: 6 * 24,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let geodetic = vfs_core::geodesy::from_ecef(centre.to_array());
        let [north, east, down] = ned_basis(geodetic.lat, geodetic.lon).map(DVec3::from_array);
        Self { pipeline, vertices, centre, up: -down, east, north }
    }
}

impl GeometryPass for Plate {
    fn prepare(&mut self, gpu: &vfs_render::Gpu, view: &FrameView) {
        let corner = |e: f64, n: f64| {
            let p = (self.centre + self.east * e + self.north * n - view.eye_ecef).as_vec3();
            let up = self.up.as_vec3();
            [p.x, p.y, p.z, up.x, up.y, up.z]
        };
        let h = 2000.0;
        let quad = [corner(-h, -h), corner(h, -h), corner(h, h), corner(-h, -h), corner(h, h), corner(-h, h)];
        gpu.queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&quad));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..6, 0..1);
    }
}

/// Mean luma of the lower third of the frame, all ground, looking north from 20 m with the sun 12
/// degrees up `ahead` or behind.
fn ground_luma(strength: f32, roughness: f32, ahead: bool) -> Option<f64> {
    let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let centre = DVec3::from(to_ecef(lat, lon, 0.0));
    capture.add_pass_with(|gpu, layout| Box::new(Plate::new(gpu, layout, strength, roughness, centre)));
    let [north, _, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let elevation = 12.0 * DEG;
    let towards = if ahead { north } else { -north };
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 20.0)),
        forward: (north * 0.97 + down * 0.25).normalize().as_vec3(),
        up: (-down).as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: (towards * elevation.cos() - down * elevation.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(6.0),
        dt: 1.0 / 60.0,
    };
    let pixels = capture.frame(&inputs).expect("capture specular ground plate");
    let rows = HEIGHT * 2 / 3..HEIGHT;
    let mut sum = 0.0;
    for y in rows.clone() {
        for x in 0..WIDTH {
            let i = ((y * WIDTH + x) * 4) as usize;
            sum += 0.2126 * f64::from(pixels[i])
                + 0.7152 * f64::from(pixels[i + 1])
                + 0.0722 * f64::from(pixels[i + 2]);
        }
    }
    Some(sum / f64::from(WIDTH * rows.len() as u32))
}

#[test]
fn a_surface_asking_for_specular_glints_towards_a_low_sun_and_mirrors_sky_away_from_it() {
    let Some(matte_ahead) = ground_luma(0.0, 0.3, true) else { return };
    let glossy_ahead = ground_luma(1.0, 0.3, true).unwrap();
    let matte_behind = ground_luma(0.0, 0.3, false).unwrap();
    let glossy_behind = ground_luma(1.0, 0.3, false).unwrap();
    assert!(
        glossy_ahead > 1.15 * matte_ahead,
        "no glint towards the sun: {glossy_ahead:.1} glossy, {matte_ahead:.1} matte"
    );
    // Away from the sun it still mirrors the sky, a little: brighter, by no more than Fresnel's
    // few per cent near grazing. A surface that saw only the ground below it would come out darker.
    assert!(
        glossy_behind > matte_behind && glossy_behind < 1.15 * matte_behind,
        "away from the sun: {glossy_behind:.1} glossy, {matte_behind:.1} matte"
    );
    // A rougher surface spreads the same glint thinner.
    let rough_ahead = ground_luma(1.0, 0.9, true).unwrap();
    assert!(rough_ahead < glossy_ahead, "{rough_ahead:.1} rough, {glossy_ahead:.1} glossy");
}
