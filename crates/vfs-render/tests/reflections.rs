//! Screen-space reflections: a mirror shows what its reflected rays meet on screen. A calm mirror
//! of ground at sea level with a red wall standing on it 300 m ahead, seen from 20 m: with the
//! reflections the mirror under the wall shows it red, where the resolve gave it the sky; beside
//! it the mirror still shows the sky; and with nothing asking for a mirror the frame is the same
//! with the reflections on or off.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{
    Capture, CloudLayer, Exposure, FrameInputs, FrameView, GeometryPass, VIEW_WGSL, depth_state,
    gbuffer_targets,
};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 96;
/// Position, normal, albedo, then the mirror's share and roughness.
const FLOATS: usize = 11;

/// Triangles in the G-buffer, each vertex with its own albedo and mirror, laid out in metres east,
/// north and up of a fixed point at sea level.
struct Scene {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    /// East, north, up; normal east, north, up; albedo; mirror share and roughness.
    local: Vec<[f32; FLOATS]>,
    centre: DVec3,
    east: DVec3,
    north: DVec3,
    up: DVec3,
}

impl Scene {
    fn new(
        gpu: &vfs_render::Gpu,
        layout: &wgpu::BindGroupLayout,
        centre: DVec3,
        local: Vec<[f32; FLOATS]>,
    ) -> Self {
        let source = format!(
            "{}
@group(0) @binding(0) var<uniform> view: View;
struct Varyings {{
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) albedo: vec3f,
    @location(2) mirror: vec2f,
}}
struct GBuffer {{
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) motion: vec2f,
    @location(3) emissive: vec4f,
}}
@vertex
fn vs_main(@location(0) position: vec3f, @location(1) normal: vec3f, @location(2) albedo: vec3f, @location(3) mirror: vec2f) -> Varyings {{
    return Varyings(view.view_proj * vec4f(position, 1.0), normal, albedo, mirror);
}}
@fragment
fn fs_main(in: Varyings) -> GBuffer {{
    return GBuffer(vec4f(in.albedo, 1.0), vec4f(normalize(in.normal), in.mirror.y), vec2f(0.0), vec4f(0.0, 0.0, 0.0, in.mirror.x));
}}",
            VIEW_WGSL.text
        );
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (FLOATS * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2],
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
            label: Some("scene"),
            size: (local.len() * FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let geodetic = vfs_core::geodesy::from_ecef(centre.to_array());
        let [north, east, down] = ned_basis(geodetic.lat, geodetic.lon).map(DVec3::from_array);
        Self { pipeline, vertices, local, centre, east, north, up: -down }
    }
}

impl GeometryPass for Scene {
    fn prepare(&mut self, gpu: &vfs_render::Gpu, view: &FrameView) {
        let axes = |e: f32, n: f32, u: f32| {
            self.east * f64::from(e) + self.north * f64::from(n) + self.up * f64::from(u)
        };
        let data: Vec<f32> = self
            .local
            .iter()
            .flat_map(|v| {
                let p = (self.centre + axes(v[0], v[1], v[2]) - view.eye_ecef).as_vec3();
                let n = axes(v[3], v[4], v[5]).normalize().as_vec3();
                [p.x, p.y, p.z, n.x, n.y, n.z, v[6], v[7], v[8], v[9], v[10]]
            })
            .collect();
        gpu.queue.write_buffer(&self.vertices, 0, bytemuck::cast_slice(&data));
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.local.len() as u32, 0..1);
    }
}

/// A rectangle as two triangles from its corners, counter-clockwise seen from its front.
fn quad(corners: [[f32; 3]; 4], normal: [f32; 3], albedo: [f32; 3], mirror: [f32; 2]) -> Vec<[f32; FLOATS]> {
    [0, 1, 2, 0, 2, 3]
        .into_iter()
        .map(|i| {
            let [e, n, u] = corners[i];
            [e, n, u, normal[0], normal[1], normal[2], albedo[0], albedo[1], albedo[2], mirror[0], mirror[1]]
        })
        .collect()
}

/// The ground, 4 km a side, asking for `mirror` (its share, its roughness), and a red wall 200 m
/// wide and 60 m tall 300 m north of the eye, facing it, asking for none.
fn scene(mirror: [f32; 2]) -> Vec<[f32; FLOATS]> {
    let h = 2000.0;
    let mut local = quad(
        [[-h, -h, 0.0], [h, -h, 0.0], [h, h, 0.0], [-h, h, 0.0]],
        [0.0, 0.0, 1.0],
        [0.2, 0.2, 0.2],
        mirror,
    );
    local.extend(quad(
        [[100.0, 300.0, 0.0], [-100.0, 300.0, 0.0], [-100.0, 300.0, 60.0], [100.0, 300.0, 60.0]],
        [0.0, -1.0, 0.0],
        [0.6, 0.04, 0.03],
        [0.0, 0.5],
    ));
    local
}

/// The scene of `mirror` at `width` by `height`, and the view looking north from 20 m, 4 degrees
/// down, with the sun 30 degrees up behind the eye.
fn setup(mirror: [f32; 2], width: u32, height: u32) -> Option<(Capture, FrameInputs)> {
    let mut capture = Capture::for_test(width, height)?;
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let centre = DVec3::from(to_ecef(lat, lon, 0.0));
    capture.add_pass_with(|gpu, layout| Box::new(Scene::new(gpu, layout, centre, scene(mirror))));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let pitch = 4.0 * DEG;
    let sun = 30.0 * DEG;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 20.0)),
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (-down * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: ((-north * 0.8 + east * 0.6) * sun.cos() - down * sun.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(6.0),
        dt: 1.0 / 60.0,
    };
    Some((capture, inputs))
}

/// The frame of the scene of `mirror`, with the reflections on or off.
fn frame(mirror: [f32; 2], reflections: bool) -> Option<Vec<u8>> {
    let (mut capture, inputs) = setup(mirror, WIDTH, HEIGHT)?;
    capture.renderer_mut().set_reflections(reflections);
    let pixels = capture.frame(&inputs).expect("capture the mirror and the wall");
    if let Ok(dir) = std::env::var("VFS_REFLECTION_SHOTS") {
        let name = format!("reflections-{}-{}.png", mirror[0], u8::from(reflections));
        let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder.write_header().and_then(|mut w| w.write_image_data(&pixels)).expect("write png");
    }
    Some(pixels)
}

/// Pixels in `columns` below the wall whose red stands 30 levels over their blue.
fn red_under_the_wall(pixels: &[u8], columns: std::ops::Range<u32>) -> usize {
    // The wall's foot is 3.8 degrees under the horizon, about 0.2 degrees over the frame's middle:
    // its lowest row is the middle one.
    let under = HEIGHT / 2 + 1;
    (under..HEIGHT)
        .flat_map(|y| columns.clone().map(move |x| ((y * WIDTH + x) * 4) as usize))
        .filter(|&i| i32::from(pixels[i]) > i32::from(pixels[i + 2]) + 30)
        .count()
}

#[test]
fn a_mirror_shows_what_stands_on_it() {
    let calm = [1.0, 0.05];
    let Some(sky) = frame(calm, false) else { return };
    let reflected = frame(calm, true).unwrap();
    // The wall spans about 18 degrees either side of the middle: 47 of the 160 columns each way.
    let under = 50..110;
    let without = red_under_the_wall(&sky, under.clone());
    let with = red_under_the_wall(&reflected, under);
    assert!(with > 1200 && without == 0, "red under the wall: {with} with reflections, {without} without");
    // Beside the wall the mirror still shows the sky; the edge columns' ray meets nothing.
    let beside = red_under_the_wall(&reflected, 0..20) + red_under_the_wall(&reflected, 140..160);
    assert_eq!(beside, 0, "red beside the wall");
    // With nothing asking for a mirror, the pass changes nothing.
    let matte = [0.0, 0.05];
    assert_eq!(frame(matte, true).unwrap(), frame(matte, false).unwrap(), "a matte frame changed");
}

/// Under an overcast a calm mirror shows the deck's grey, as the sky above it is: the resolve's
/// mirror (`reflected`) gave the clear sky's blue under a full deck, as its sky came from the
/// clear sky's table alone. A dark grey mirror 4 km a side seen from 20 m, 2 degrees down, under a
/// full deck from 600 to 1 500 m: the mirror below the horizon is about as neutral as the deck
/// above it, where it had been 53 levels bluer than red against the deck's 2.
#[test]
fn a_calm_mirror_under_an_overcast_shows_the_deck() {
    let (w, h) = (160u32, 96u32);
    let Some(mut capture) = Capture::for_test(w, h) else { return };
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let centre = DVec3::from(to_ecef(lat, lon, 0.0));
    let s = 2000.0;
    let plate = quad(
        [[-s, -s, 0.0], [s, -s, 0.0], [s, s, 0.0], [-s, s, 0.0]],
        [0.0, 0.0, 1.0],
        [0.05, 0.05, 0.05],
        [1.0, 0.05],
    );
    capture.add_pass_with(|gpu, layout| Box::new(Scene::new(gpu, layout, centre, plate)));
    capture.renderer_mut().set_clouds(Some(CloudLayer {
        base_m: 600.0,
        top_m: 1500.0,
        ground_m: 0.0,
        coverage: 1.0,
        visibility_m: 50_000.0,
        wind_ecef: glam::Vec3::ZERO,
        cirrus: 0.0,
        cirrus_m: 0.0,
    }));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let pitch = 2.0 * DEG;
    let sun = 40.0 * DEG;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 20.0)),
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (-down * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: ((-north * 0.8 + east * 0.6) * sun.cos() - down * sun.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let px = capture.frame(&inputs).expect("the mirror under the deck");
    // Blue over red, averaged over rows.
    let blue_over_red = |rows: std::ops::Range<u32>| {
        let n = f64::from(rows.len() as u32 * w);
        rows.flat_map(|y| (0..w).map(move |x| ((y * w + x) * 4) as usize))
            .map(|i| f64::from(px[i + 2]) - f64::from(px[i]))
            .sum::<f64>()
            / n
    };
    let (deck, mirror) = (blue_over_red(0..h / 3), blue_over_red(h * 2 / 3..h));
    println!("blue over red: deck {deck:.1}, mirror {mirror:.1}");
    assert!(mirror < deck + 12.0, "the mirror is {mirror:.1} bluer than red under a deck {deck:.1}");
}

/// A wave's face tilted away from the eye sends its reflection under the horizon, and on the sea
/// that ray meets the next wave and goes on to the sky over the horizon: the resolve shades it
/// with the sky there, not the ground. A mirror plate seen from 20 m, 4 degrees down: in the lower
/// third of the frame, 11 to 24 degrees under the eye, the plate level mirrors the sky; its normal
/// tilted 15 degrees north, away from the eye, it mirrors the eye's rays 6 to 19 degrees under the
/// horizon, and, met more grazingly, is brighter (161 levels against 80). Shaded as the ground it
/// was half as bright (50): such faces left a rough sea at a grazing view strewn with dark
/// pixels, which the temporal pass smeared into rows of specks (KBOS 04R in a 25 kt wind; with 5
/// degrees of tilt, the lower third still mirrors the sky, and the two agree). Reflections on
/// screen are off, so the resolve alone shades the mirror.
#[test]
fn a_face_tilted_away_mirrors_the_sky_over_the_horizon() {
    let Some(level) = tilted_mirror(0.0) else { return };
    let tilted = tilted_mirror(15.0).unwrap();
    println!("mirror brightness: level {level:.1}, its face tilted away 15 degrees {tilted:.1}");
    assert!(
        tilted > 0.8 * level,
        "a face tilted away shows {tilted:.1} where the level mirror shows {level:.1}"
    );
}

/// A face shades as level from where its normal is 0.85 up, some 32 degrees off it: tilted more,
/// as tilted (a glass wall, a curved fuselage), its reflection blending across the horizon over a
/// band that widens with the tilt. Turning level, that band closes, and its rays under the horizon
/// go on to the sky over it as a level face's do, so a curved glossy face has no seam where it
/// turns level. The mirror plate tilted 31 and 32.6 degrees shows much the same; before, the more
/// tilted one shaded its rays under the horizon as the ground's and showed it much darker
/// (Antigravity found it).
#[test]
fn a_face_turning_level_has_no_seam() {
    let Some(level) = tilted_mirror(31.0) else { return };
    let tilted = tilted_mirror(32.6).unwrap();
    println!("mirror brightness: tilted 31 degrees (level) {level:.1}, 32.6 degrees (tilted) {tilted:.1}");
    assert!(
        (tilted - level).abs() < 0.1 * level,
        "tilted past level the mirror shows {tilted:.1} where on the level side it shows {level:.1}"
    );
}

/// The mean brightness of the lower third of a frame of a mirror plate 4 km a side, its normal
/// tilted `tilt_deg` north (away from the eye), seen from 20 m, 4 degrees down. None without a
/// GPU.
fn tilted_mirror(tilt_deg: f32) -> Option<f64> {
    let (w, h) = (160u32, 96u32);
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let centre = DVec3::from(to_ecef(lat, lon, 0.0));
    let mut capture = Capture::for_test(w, h)?;
    let s = 2000.0;
    let t = tilt_deg.to_radians();
    let plate = quad(
        [[-s, -s, 0.0], [s, -s, 0.0], [s, s, 0.0], [-s, s, 0.0]],
        [0.0, t.sin(), t.cos()],
        [0.02, 0.03, 0.04],
        [1.0, 0.05],
    );
    capture.add_pass_with(|gpu, layout| Box::new(Scene::new(gpu, layout, centre, plate)));
    capture.renderer_mut().set_reflections(false);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let pitch = 4.0 * DEG;
    let sun = 40.0 * DEG;
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 20.0)),
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (-down * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 40.0f32.to_radians(),
        sun: ((-north * 0.8 + east * 0.6) * sun.cos() - down * sun.sin()).normalize().as_vec3(),
        exposure: Exposure::Manual(8.0),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let px = capture.frame(&inputs).expect("the tilted mirror");
    let rows = h * 2 / 3..h;
    let n = f64::from(rows.len() as u32 * w);
    Some(
        rows.flat_map(|y| (0..w).map(move |x| ((y * w + x) * 4) as usize))
            .map(|i| px[i..i + 3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0)
            .sum::<f64>()
            / n,
    )
}

/// A calm mirror shows the clouds over it: the sky a ray meets is the sky the frame shows in its
/// direction, cumulus and all, where the resolve's mirror had only the clear sky's table. A dark
/// mirror 4 km a side seen from 20 m, 2 degrees down, under broken cumulus from 1 500 to 2 500 m:
/// with the reflections the mirror's brightness varies with the clouds over it, several times
/// as much as the clear sky's smooth gradient did.
#[test]
fn a_calm_mirror_shows_the_clouds() {
    let (w, h) = (160u32, 96u32);
    let shot = |reflections: bool| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(w, h)?;
        let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
        let centre = DVec3::from(to_ecef(lat, lon, 0.0));
        let s = 2000.0;
        let plate = quad(
            [[-s, -s, 0.0], [s, -s, 0.0], [s, s, 0.0], [-s, s, 0.0]],
            [0.0, 0.0, 1.0],
            [0.05, 0.05, 0.05],
            [1.0, 0.05],
        );
        capture.add_pass_with(|gpu, layout| Box::new(Scene::new(gpu, layout, centre, plate)));
        capture.renderer_mut().set_reflections(reflections);
        capture.renderer_mut().set_clouds(Some(CloudLayer {
            base_m: 1500.0,
            top_m: 2500.0,
            ground_m: 0.0,
            coverage: 0.5,
            visibility_m: 50_000.0,
            wind_ecef: glam::Vec3::ZERO,
            cirrus: 0.0,
            cirrus_m: 0.0,
        }));
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let pitch = 2.0 * DEG;
        let sun = 40.0 * DEG;
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 20.0)),
            forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
            up: (-down * pitch.cos() + north * pitch.sin()).as_vec3(),
            fov_y: 40.0f32.to_radians(),
            sun: ((-north * 0.8 + east * 0.6) * sun.cos() - down * sun.sin()).normalize().as_vec3(),
            exposure: Exposure::Manual(8.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        let pixels = capture.frame(&inputs).expect("the mirror under cumulus");
        if let Ok(dir) = std::env::var("VFS_REFLECTION_SHOTS") {
            let name = format!("clouds-{}.png", u8::from(reflections));
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut wr| wr.write_image_data(&pixels)).expect("write png");
        }
        Some(pixels)
    };
    let Some(without) = shot(false) else { return };
    let with = shot(true).unwrap();
    // How much the mirror's brightness strays from one pixel to the next across each row, below
    // the horizon where the sky it mirrors is on screen: from just under the horizon (about row
    // 43) to the rows mirroring the top of the frame, short of the screen edge's fade.
    let roughness = |px: &[u8]| {
        let luma = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            0.2126 * f64::from(px[i]) + 0.7152 * f64::from(px[i + 1]) + 0.0722 * f64::from(px[i + 2])
        };
        let rows = h * 13 / 24..h * 13 / 16;
        let n = f64::from(rows.len() as u32 * (w - 1));
        rows.flat_map(|y| (1..w).map(move |x| (x, y)))
            .map(|(x, y)| (luma(x, y) - luma(x - 1, y)).abs())
            .sum::<f64>()
            / n
    };
    let (smooth, clouded) = (roughness(&without), roughness(&with));
    println!("mirror's change across a row: {smooth:.2} without the reflections, {clouded:.2} with");
    assert!(clouded > 3.0 * smooth + 0.3, "{clouded:.2} with the reflections against {smooth:.2}");
}

/// From above a cloud deck, water under it shows nothing of its reflections: the cloud composite
/// keeps in the frame's alpha what shows past it, and the reflections change only that. A calm
/// mirror 40 km a side seen from 3 km, 10 degrees down, over a full deck from 600 to 2 000 m: the
/// sky the hidden water would mirror is on screen, clear blue over the deck where the resolve's
/// mirror under it is the deck's grey, so a reflection let through would show. The frame is the
/// same with the reflections as without, to a level.
#[test]
fn water_under_a_deck_shows_no_reflections_from_above() {
    let shot = |reflections: bool| -> Option<Vec<u8>> {
        let mut capture = Capture::for_test(WIDTH, HEIGHT)?;
        let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
        let centre = DVec3::from(to_ecef(lat, lon, 0.0));
        let s = 20_000.0;
        let plate = quad(
            [[-s, -s, 0.0], [s, -s, 0.0], [s, s, 0.0], [-s, s, 0.0]],
            [0.0, 0.0, 1.0],
            [0.05, 0.05, 0.05],
            [1.0, 0.05],
        );
        capture.add_pass_with(|gpu, layout| Box::new(Scene::new(gpu, layout, centre, plate)));
        capture.renderer_mut().set_reflections(reflections);
        capture.renderer_mut().set_clouds(Some(CloudLayer {
            base_m: 600.0,
            top_m: 2000.0,
            ground_m: 0.0,
            coverage: 1.0,
            visibility_m: 50_000.0,
            wind_ecef: glam::Vec3::ZERO,
            cirrus: 0.0,
            cirrus_m: 0.0,
        }));
        let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
        let pitch = 10.0 * DEG;
        let sun = 40.0 * DEG;
        let inputs = FrameInputs {
            eye_ecef: DVec3::from(to_ecef(lat, lon, 3000.0)) - north * 15_000.0,
            forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
            up: (-down * pitch.cos() + north * pitch.sin()).as_vec3(),
            fov_y: 40.0f32.to_radians(),
            sun: ((-north * 0.8 + east * 0.6) * sun.cos() - down * sun.sin()).normalize().as_vec3(),
            exposure: Exposure::Manual(12.0),
            dt: 1.0 / 60.0,
        };
        let _ = capture.frame(&inputs).expect("warm-up");
        Some(capture.frame(&inputs).expect("over the deck"))
    };
    let Some(without) = shot(false) else { return };
    let with = shot(true).unwrap();
    let most = without.iter().zip(&with).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
    assert!(most <= 1, "the reflections changed the deck's top by {most} levels");
}

/// The pass's GPU time at 1600 by 900 with the lower half of the frame a mirror: ignored by
/// default, as it times rather than tests. Run it with `--ignored --nocapture` on the GPU to
/// measure; lavapipe's figures are a CPU's.
#[test]
#[ignore]
fn measure_the_reflections_cost() {
    let Some((mut capture, inputs)) = setup([1.0, 0.05], 1600, 900) else { return };
    if !capture.set_gpu_timing(true) {
        eprintln!("Skipping: {} has no timestamp queries", capture.adapter());
        return;
    }
    let mut totals = std::collections::BTreeMap::<&str, Vec<f64>>::new();
    for frame in 0..8 {
        capture.time_frame(&inputs).unwrap();
        if frame >= 2 {
            for (name, ms) in capture.gpu_times().expect("timing is on") {
                totals.entry(name).or_default().push(ms);
            }
        }
    }
    for name in ["gbuffer", "lighting", "lamp light", "reflections"] {
        let mut ms = totals.remove(name).unwrap_or_default();
        ms.sort_by(f64::total_cmp);
        println!("{name}: median {:.1} ms of {} frames on {}", ms[ms.len() / 2], ms.len(), capture.adapter());
    }
}
