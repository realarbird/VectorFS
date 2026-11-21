//! Low visibility on the GPU: in 2 km haze the ground's contrast washes out to the haze's own
//! light; back at the clear atmosphere's visibility the frame is the clear frame, byte for byte.

use glam::DVec3;
use vfs_core::geodesy::{ned_basis, to_ecef};
use vfs_core::math::DEG;
use vfs_render::{Capture, Exposure, FrameInputs};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

/// The spread of brightness across the frame.
fn spread(pixels: &[u8]) -> f64 {
    let luma: Vec<f64> =
        pixels.chunks(4).map(|p| p[..3].iter().map(|&c| f64::from(c)).sum::<f64>() / 3.0).collect();
    let mean = luma.iter().sum::<f64>() / luma.len() as f64;
    (luma.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / luma.len() as f64).sqrt()
}

#[test]
fn haze_washes_out_the_distance_and_clear_air_leaves_the_frame_alone() {
    let Some(mut capture) = Capture::for_test(WIDTH, HEIGHT) else {
        return;
    };
    capture.add_reference_ground();
    let (lat, lon) = (43.6 * DEG, -110.7 * DEG);
    let [north, east, down] = ned_basis(lat, lon).map(DVec3::from_array);
    let up = -down;
    let pitch = 4.0f64.to_radians();
    let inputs = FrameInputs {
        eye_ecef: DVec3::from(to_ecef(lat, lon, 300.0)),
        // Looking north, 4 degrees down: ground from 1 km out to the horizon, a strip of sky.
        forward: (north * pitch.cos() + down * pitch.sin()).as_vec3(),
        up: (up * pitch.cos() + north * pitch.sin()).as_vec3(),
        fov_y: 30.0f32.to_radians(),
        sun: (up * 0.6 + east * 0.8).normalize().as_vec3(),
        exposure: Exposure::Manual(10.0),
        dt: 1.0 / 60.0,
    };
    let mut shot = |visibility: f32| {
        // A hazy layer up to 1 000 m over the ground.
        capture.renderer_mut().set_visibility(visibility, 1_000.0);
        let _ = capture.frame(&inputs).expect("warm-up");
        capture.frame(&inputs).expect("frame")
    };
    let clear = shot(50_000.0);
    let hazy = shot(2_000.0);
    let again = shot(50_000.0);
    assert!(clear == again, "clear air after haze is not the clear frame");
    let (sharp, washed) = (spread(&clear), spread(&hazy));
    eprintln!("brightness spread: {sharp:.1} clear, {washed:.1} in 2 km haze");
    assert!(washed < 0.5 * sharp, "2 km haze leaves {washed:.1} of {sharp:.1} spread");
    if let Ok(dir) = std::env::var("VFS_FOG_SHOTS") {
        for (name, pixels) in [("clear.png", &clear), ("hazy.png", &hazy)] {
            let file = std::fs::File::create(std::path::Path::new(&dir).join(name)).expect("png");
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
            encoder.set_color(png::ColorType::Rgba);
            encoder.write_header().and_then(|mut w| w.write_image_data(pixels)).expect("write png");
        }
    }
}

/// Evaluate the shared shader itself, including the long rays used for the sky and stars.
#[test]
fn curved_layer_counts_only_the_part_of_the_ray_below_its_top() {
    let Some(capture) = Capture::for_test(1, 1) else { return };
    let gpu = capture.gpu();
    let source = [
        vfs_render::VIEW_WGSL.text,
        vfs_render::FOG_WGSL.text,
        r#"
        var<private> view: View;
        @group(0) @binding(0) var<storage, read_write> paths: array<f32>;
        @compute @workgroup_size(1) fn probe() {
            view.ecef_to_local[2].z = 1.0;
            view.fog = vec4f(0.0, 1000.0, 500.0, 0.0);
            paths[0] = fog_path(vec3f(1e6, 0, 0));
            paths[1] = fog_path(vec3f(200, 0, 0));
            paths[2] = fog_path(vec3f(0));
            view.fog.z = 1500.0;
            paths[3] = fog_path(vec3f(1e6, 0, 0));
            // Both ends above. A 400 km ray dips at a sine of -0.02.
            paths[4] = fog_path(vec3f(sqrt(1.0 - 0.02*0.02), 0, -0.02) * 4e5);
            paths[5] = fog_path(vec3f(0, 0, -2000));
            view.fog.z = 999.875;
            paths[6] = fog_path(vec3f(0, 0, 2000));
            view.fog.z = 1000.0;
            paths[7] = fog_path(vec3f(1e6, 0, 0));
        }
        "#,
    ]
    .join("\n");
    let shader = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("fog path cases"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("fog path cases"),
        layout: None,
        module: &shader,
        entry_point: Some("probe"),
        compilation_options: Default::default(),
        cache: None,
    });
    let output = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("fog path lengths"),
        size: 8 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: output.as_entire_binding() }],
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    gpu.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    wgpu::util::DownloadBuffer::read_buffer(&gpu.device, &gpu.queue, &output.slice(..), move |bytes| {
        tx.send(bytes.map(|data| bytemuck::cast_slice::<u8, f32>(&data).to_vec())).unwrap();
    });
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let paths = rx.recv().unwrap().unwrap();
    let radius = 6_371_000_f64;
    let chord = 2.0 * ((radius * 0.02).powi(2) - 2.0 * radius * 500.0).sqrt();
    let entry = 1000.0 / (1.0 + (1.0 - 1000.0 / radius).sqrt());
    let expected = [(1000.0 * radius).sqrt(), 200.0, 0.0, 0.0, chord, 2000.0 - entry, 0.125, 0.0];
    for (i, (measured, expected)) in paths.iter().zip(expected).enumerate() {
        let tolerance = (expected * 2e-6).max(1e-5);
        assert!((f64::from(*measured) - expected).abs() < tolerance, "case {i}: {measured} vs {expected}");
    }
}
