//! Shader hot reload: a changed file rebuilds its pipeline, a broken one keeps the last good
//! pipeline and says why, and the renderer's own files read back as they were embedded.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use vfs_render::{Capture, Gpu, Hot, Reloads, Shader};

/// A compute shader that writes `value` into the first word of its storage buffer.
fn writing(value: u32) -> String {
    format!(
        "@group(0) @binding(0) var<storage, read_write> out: array<u32>;\n\
         @compute @workgroup_size(1)\nfn main() {{ out[0] = {value}u; }}\n"
    )
}

/// A file of its own in the system temporary directory, so parallel runs never share one.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vfs-hot-reload-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("shader.wgsl")
}

/// Writes `text` and moves the file's modification time on by `step` seconds from `base`, so a
/// change is seen whatever the file system's timestamp resolution.
fn write(path: &PathBuf, text: &str, base: SystemTime, step: u64) {
    std::fs::write(path, text).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(base + Duration::from_secs(step)).unwrap();
}

/// Runs the pipeline once and reads back what it wrote.
fn run(gpu: &Gpu, pipeline: &wgpu::ComputePipeline, layout: &wgpu::BindGroupLayout) -> u32 {
    let device = &gpu.device;
    let storage = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 4,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: storage.as_entire_binding() }],
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&storage, 0, &readback, 0, 4);
    gpu.queue.submit([encoder.finish()]);
    readback.slice(..).map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let value = u32::from_le_bytes(readback.slice(..).get_mapped_range().unwrap()[..4].try_into().unwrap());
    readback.unmap();
    value
}

#[test]
fn a_changed_file_rebuilds_its_pipeline_and_a_broken_one_keeps_the_last() {
    let Some(capture) = Capture::for_test(8, 8) else { return };
    let gpu = capture.gpu();
    let path = scratch("rebuild");
    let base = SystemTime::now();
    let first = writing(1);
    write(&path, &first, base, 0);
    let shader = Shader {
        text: Box::leak(first.into_boxed_str()),
        path: Box::leak(path.to_str().unwrap().to_owned().into_boxed_str()),
    };
    let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: false },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let pipeline_layout = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let mut hot = Hot::new(gpu, "test", vec![shader.into()], move |gpu, source| {
        let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        })
    });
    assert_eq!(run(gpu, &hot, &layout), 1);

    // The file is as embedded: the first look rebuilds nothing.
    let mut reloads = Reloads::default();
    assert!(!hot.refresh(gpu, &mut reloads));
    assert!(reloads.rebuilt.is_empty() && reloads.failed.is_empty(), "{reloads:?}");

    write(&path, &writing(2), base, 1);
    assert!(hot.refresh(gpu, &mut reloads));
    assert_eq!(reloads.rebuilt, ["test"]);
    assert_eq!(run(gpu, &hot, &layout), 2);

    // A typo: the pipeline stays as it was, and the error names the file's lines.
    write(&path, "fn main( {", base, 2);
    let mut reloads = Reloads::default();
    assert!(!hot.refresh(gpu, &mut reloads));
    assert!(reloads.rebuilt.is_empty());
    let [(label, error)] = reloads.failed.as_slice() else { panic!("{reloads:?}") };
    assert_eq!(*label, "test");
    assert!(error.contains("shader.wgsl"), "{error}");
    assert_eq!(run(gpu, &hot, &layout), 2);

    // It is said once, not on every look until the file changes.
    let mut reloads = Reloads::default();
    assert!(!hot.refresh(gpu, &mut reloads));
    assert!(reloads.failed.is_empty(), "{reloads:?}");

    // Valid WGSL that doesn't fit the pipeline fails validation the same way.
    write(&path, "@compute @workgroup_size(1) fn elsewhere() {}\n", base, 3);
    assert!(!hot.refresh(gpu, &mut reloads));
    assert_eq!(reloads.failed.len(), 1, "{reloads:?}");
    assert_eq!(run(gpu, &hot, &layout), 2);

    write(&path, &writing(3), base, 4);
    assert!(hot.refresh(gpu, &mut Reloads::default()));
    assert_eq!(run(gpu, &hot, &layout), 3);

    // A file that is gone is reported, and the pipeline kept.
    std::fs::remove_file(&path).unwrap();
    let mut reloads = Reloads::default();
    assert!(!hot.refresh(gpu, &mut reloads));
    assert_eq!(reloads.failed.len(), 1, "{reloads:?}");
    assert_eq!(run(gpu, &hot, &layout), 3);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// Every file the renderer and the reference ground draw with is where its pipeline will look for
/// it, with the text it was built from, so the first reload rebuilds nothing.
#[test]
fn the_renderers_shaders_read_back_from_the_source_tree_as_embedded() {
    let Some(mut capture) = Capture::for_test(8, 8) else { return };
    capture.add_reference_ground();
    let reloads = capture.reload();
    assert!(reloads.rebuilt.is_empty() && reloads.failed.is_empty(), "{reloads:?}");
}
