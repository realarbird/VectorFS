//! The airport pass draws taxiway paint yellow and runway paint white, looked at straight down.

use std::sync::Arc;

use vfs_airport::AirportPass;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::types::{TerrainQuality, TerrainSample, TerrainSampler, TerrainSurface};
use vfs_render::glam::DVec3;
use vfs_render::{
    Capture, Exposure, FrameInputs, FrameView, GeometryPass, Gpu, VIEW_WGSL, depth_state, gbuffer_targets,
};
use vfs_world::airports::find_airport;
use vfs_world::pavement::PavementLayout;

/// Level ground at 1 950 m, so the paint lies flat where the test expects it.
#[derive(Debug)]
struct Flat;

const GROUND: f64 = 1_950.0;

impl TerrainSampler for Flat {
    fn sample(&self, _lat: f64, _lon: f64) -> TerrainSample {
        TerrainSample {
            height_ellipsoid: GROUND,
            height_msl: GROUND,
            normal: [0.0, 0.0, 1.0],
            friction: 0.42,
            surface: TerrainSurface::Grass,
            quality: TerrainQuality::Dem,
            tile_key: String::new(),
            patch_hash: String::new(),
        }
    }
    fn geoid(&self, _lat: f64, _lon: f64) -> f64 {
        0.0
    }
    fn ready(&self, _lat: f64, _lon: f64) -> bool {
        true
    }
}

/// The middle pixel looking straight down from 3 m above `(lat, lon)` at KJAC with a 6 degree
/// field, under a high sun: 0.31 m across, so a 15 cm line fills the middle of the frame.
fn straight_down(lat: f64, lon: f64) -> Option<[u8; 3]> {
    let mut capture = Capture::for_test(64, 64)?;
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    controller.set_airport(Some(find_airport("KJAC").unwrap()), Some("19".into()));
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, GROUND + 3.0)),
        forward: down.as_vec3(),
        up: north.as_vec3(),
        fov_y: 6.0f32.to_radians(),
        sun: (-down * 0.9 + east * 0.3 + north * 0.3).normalize().as_vec3(),
        exposure: Exposure::Manual(2.5),
        dt: 1.0 / 60.0,
    };
    let _ = capture.frame(&inputs).expect("warm-up");
    let pixels = capture.frame(&inputs).expect("frame");
    let middle = (32 * 64 + 32) * 4;
    Some([pixels[middle], pixels[middle + 1], pixels[middle + 2]])
}

#[test]
fn taxiway_paint_is_yellow_and_runway_paint_white() {
    let airport = find_airport("KJAC").unwrap();
    let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
    // A vertex in the middle of taxiway A, the parallel taxiway, far from the runway.
    let a = layout.taxiways().iter().find(|t| t.name.as_deref() == Some("A")).unwrap();
    let p = a.points[a.points.len() / 2];
    let Some(taxiway) = straight_down(p[0], p[1]) else { return };
    // The runway's centreline about halfway down: white paint, unless a gap between stripes is
    // under the eye, so a few places are tried.
    let r = &airport.runways[0];
    let runway = [0.5, 0.505, 0.51, 0.515, 0.52]
        .into_iter()
        .filter_map(|t| straight_down(r.lat + (r.end_lat - r.lat) * t, r.lon + (r.end_lon - r.lon) * t))
        .find(|pixel| pixel[2] > 40)
        .expect("no runway centreline stripe under any of the eyes");
    eprintln!("taxiway {taxiway:?}, runway {runway:?}");
    let [r, g, b] = taxiway.map(f32::from);
    // Yellow: red at least green, and both well above blue, which white paint is not.
    assert!(r > 60.0 && r >= g && g > 2.0 * b, "taxiway paint is not yellow: {taxiway:?}");
    let [r, g, b] = runway.map(f32::from);
    assert!(b > 0.8 * r && (r - g).abs() < 0.15 * r, "runway paint is not white: {runway:?}");
}

/// From 2 km out on KJAC's final for 19 at night, the inset centreline lights show down the far
/// half of the runway. An opaque wall closer than that half must hide every one.
#[test]
fn centreline_lights_show_over_the_asphalt_and_behind_a_wall_they_disappear() {
    let Some(mut capture) = Capture::for_test(320, 240) else { return };
    let mut controller = None;
    capture.add_pass_with(|gpu, layout| {
        let pass = AirportPass::new(gpu, layout);
        controller = Some(pass.controller());
        Box::new(pass)
    });
    let controller = controller.expect("the airport pass was not built");
    controller.set_surface(Arc::new(Flat));
    let airport = find_airport("KJAC").unwrap();
    let r = airport.runways.iter().find(|r| r.id == "19").unwrap().clone();
    controller.set_airport(Some(airport), Some("19".into()));
    let [_, _, down] = ned_basis(r.lat, r.lon).map(DVec3::from_array);
    let threshold = DVec3::from(to_ecef(r.lat, r.lon, GROUND));
    let along = (DVec3::from(to_ecef(r.end_lat, r.end_lon, GROUND)) - threshold).normalize();
    // On a 3 degree path, 2 km out, looking at the runway's middle.
    let eye = threshold - along * 2_000.0 - down * 2_000.0 * 3f64.to_radians().tan();
    let middle = threshold + along * (0.5 * r.length);
    let forward = (middle - eye).normalize();
    let up = (-down - forward * forward.dot(-down)).normalize();
    let inputs = FrameInputs {
        eye_ecef: eye,
        forward: forward.as_vec3(),
        up: up.as_vec3(),
        fov_y: 30f32.to_radians(),
        sun: (down * 0.5 + along).normalize().as_vec3(),
        exposure: Exposure::Auto { compensation_ev: 0.0 },
        dt: 1.0,
    };
    for _ in 0..3 {
        let _ = capture.frame(&inputs).expect("frame");
    }
    let pixels = capture.frame(&inputs).expect("frame");
    // The centre column from the runway's middle (row 120) out towards its far end.
    let lit_rows = |pixels: &[u8]| {
        (100..120)
            .filter(|&y| (159..=161).any(|x| pixels[(y * 320 + x) * 4..][..3].iter().any(|&c| c > 60)))
            .count()
    };
    let lit = lit_rows(&pixels);
    assert!(lit >= 5, "only {lit} of 20 rows along the far half of the centreline are lit");

    // The middle of the runway is 2,963 m forward. The wall at 2,800 m covers all
    // the rows above its middle, while nearer approach lights are still in front.
    let inputs = FrameInputs { exposure: Exposure::Manual(0.18 * 8192.0), ..inputs };
    capture.frame(&inputs).expect("warm-up with fixed exposure");
    let visible = lit_rows(&capture.frame(&inputs).expect("frame without wall"));
    assert!(visible >= 5, "fixed exposure shows only {visible} centreline rows");
    capture.add_pass_with(|gpu, layout| Box::new(Wall::new(gpu, layout)));
    capture.frame(&inputs).expect("warm-up with wall");
    let blocked = lit_rows(&capture.frame(&inputs).expect("frame with wall"));
    eprintln!("far centreline: {visible} rows at fixed exposure, {blocked} behind the wall");
    assert_eq!(blocked, 0, "lamps shining through the opaque wall");
}

struct Wall(wgpu::RenderPipeline);

impl Wall {
    fn new(gpu: &Gpu, view_layout: &wgpu::BindGroupLayout) -> Self {
        let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("opaque wall at 2800 m"),
            source: wgpu::ShaderSource::Wgsl(
                [
                    VIEW_WGSL.text,
                    r#"
                @group(0) @binding(0) var<uniform> view: View;
                @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
                    return vec4f(uv * 2.0 - 1.0, view.view_proj[3].z / 2800.0, 1.0);
                }
                struct Surface {
                    @location(0) albedo: vec4f, @location(1) normal: vec4f,
                    @location(2) motion: vec2f, @location(3) emissive: vec4f,
                }
                @fragment fn fs() -> Surface {
                    return Surface(vec4f(0,0,0,1), vec4f(1,0,0,1), vec2f(0), vec4f(0));
                }
            "#,
                ]
                .join("\n")
                .into(),
            ),
        });
        let layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(view_layout)],
            immediate_size: 0,
        });
        Self(gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wall"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &gbuffer_targets(),
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(depth_state()),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        }))
    }
}

impl GeometryPass for Wall {
    fn prepare(&mut self, _: &Gpu, _: &FrameView) {}
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.0);
        pass.draw(0..3, 0..1);
    }
}

/// Beside the paint the taxiway is asphalt: grey, neither the paint's yellow nor nothing.
#[test]
fn taxiways_are_asphalt_beside_their_paint() {
    let airport = find_airport("KJAC").unwrap();
    let layout = PavementLayout::for_airport(&airport).unwrap().unwrap();
    let a = layout.taxiways().iter().find(|t| t.name.as_deref() == Some("A")).unwrap();
    let (p, q) = (a.points[a.points.len() / 2], a.points[a.points.len() / 2 + 1]);
    let [north, east] = vfs_world::airports::metres_per_radian(p[0]);
    // 4 m to the left of the centreline, in metres east and north, back to radians.
    let (dn, de) = ((q[0] - p[0]) * north, (q[1] - p[1]) * east);
    let l = dn.hypot(de);
    let (lat, lon) = (p[0] + 4.0 * (de / l) / north, p[1] - 4.0 * (dn / l) / east);
    let Some(pixel) = straight_down(lat, lon) else { return };
    eprintln!("beside taxiway A's paint {pixel:?}");
    let [r, g, b] = pixel.map(f32::from);
    assert!(r > 8.0, "nothing under the eye: {pixel:?}");
    assert!((r - b).abs() < 0.25 * r && (r - g).abs() < 0.2 * r, "not grey asphalt: {pixel:?}");
}

/// Rubber darkens a runway's touchdown zones along the main gear's tracks, not the asphalt
/// beside them, and is gone by the middle of the runway.
#[test]
fn touchdown_zones_carry_rubber_along_the_gear_tracks() {
    let airport = find_airport("KJAC").unwrap();
    let r = airport.runways.iter().find(|r| r.id == "19").unwrap().clone();
    let [north, east] = vfs_world::airports::metres_per_radian(r.lat);
    let (dn, de) = ((r.end_lat - r.lat) * north, (r.end_lon - r.lon) * east);
    let l = dn.hypot(de);
    let (dn, de) = (dn / l, de / l);
    // `along` from the threshold, `across` to the side, in radians of latitude and longitude.
    let at = |along: f64, across: f64| {
        (r.lat + (dn * along - de * across) / north, r.lon + (de * along + dn * across) / east)
    };
    // The median grey of the asphalt (leaving out paint) at a few places along.
    let median = |along: f64, across: f64| -> Option<f64> {
        let mut greys: Vec<f64> = Vec::new();
        for step in 0..7 {
            let (lat, lon) = at(along + 9.0 * f64::from(step), across);
            let pixel = straight_down(lat, lon)?;
            let grey = pixel.map(f64::from).iter().sum::<f64>() / 3.0;
            if grey < 110.0 {
                greys.push(grey);
            }
        }
        greys.sort_by(f64::total_cmp);
        greys.get(greys.len() / 2).copied()
    };
    let Some(track) = median(380.0, 3.8) else { return };
    let beside = median(380.0, 13.0).unwrap();
    let midfield = median(r.length / 2.0 - 30.0, 3.8).unwrap();
    eprintln!("rubber: track {track:.1}, beside it {beside:.1}, the track at midfield {midfield:.1}");
    assert!(track < 0.85 * beside, "the touchdown zone's track {track:.1} against {beside:.1} beside it");
    assert!(
        (midfield - beside).abs() < 0.08 * beside,
        "rubber at midfield: {midfield:.1} against {beside:.1}"
    );
}
