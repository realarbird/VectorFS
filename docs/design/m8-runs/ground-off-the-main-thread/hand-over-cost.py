p='crates/vfs-terrain/src/lib.rs'
s=open(p).read()
mark="    /// docs/design/m8-ground-pictures.md: a picture that arrives before its node is built is kept for it,\n"
assert s.count(mark)==1
t='''    #[test]
    #[ignore = "throwaway: what a piece costs on the main thread besides its building"]
    fn throwaway_what_a_piece_costs_going_up() {
        use vfs_render::Capture;
        use vfs_world::geoid::Geoid;
        let Some(mut capture) = Capture::for_test(8, 8) else { panic!("no adapter") };
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../public/assets/geoid-egm96-15.pgm");
        let surface =
            SurfaceSnapshot::new(Arc::new(Geoid::parse_pgm(&std::fs::read(path).unwrap()).unwrap()));
        let link = TerrainLink::new(Arc::new(WorldTerrain::new(surface.clone())));
        capture.add_pass_with(|gpu, layout| {
            let terrain = Terrain::with(gpu, layout, link.clone(), imagery::Imagery::offline(gpu), landcover::LandCover::offline(gpu));
            for per_frame in [1_usize, 4, 16, 32, 48] {
                let (mut build, mut aside, mut up, mut submit) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                let mut kept = Vec::new();
                for frame in 0..60_u32 {
                    let mut built = Vec::new();
                    for i in 0..per_frame as u32 {
                        let key = TileKey { z: 16, x: 12_600 + frame * 4 + i % 4, y: 23_900 + i / 4 + per_frame as u32 * 16 };
                        let t = Instant::now();
                        built.push(mesh::build(&surface, &link.floors, key).unwrap());
                        build.push(t.elapsed().as_secs_f64() * 1e3);
                    }
                    let t = Instant::now();
                    let mut views = Vec::new();
                    for b in &built {
                        let bytes: &[u8] = bytemuck::cast_slice(&b.vertices);
                        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("terrain node"),
                            size: bytes.len() as u64,
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        let size = wgpu::BufferSize::new(bytes.len() as u64).unwrap();
                        let mut view = gpu.queue.write_buffer_with(&buffer, 0, size).unwrap();
                        view.copy_from_slice(bytes);
                        views.push(view);
                        kept.push(buffer);
                    }
                    aside.push(t.elapsed().as_secs_f64() * 1e3);
                    let t = Instant::now();
                    drop(views);
                    up.push(t.elapsed().as_secs_f64() * 1e3);
                    let t = Instant::now();
                    gpu.queue.submit([]);
                    submit.push(t.elapsed().as_secs_f64() * 1e3);
                    std::thread::sleep(Duration::from_millis(5));
                }
                let m = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); (v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]) };
                let bytes = (GRIDV * size_of::<mesh::Vertex>()) as f64 / 1024.0;
                println!("{per_frame:2} a frame of {bytes:.0} KB: building each {:.3?}, made and filled all {:.3?}, handed over all {:.3?}, submit {:.3?} (middle, 99%, most, ms)", m(&mut build), m(&mut aside), m(&mut up), m(&mut submit));
            }
            Box::new(terrain)
        });
    }
    const GRIDV: usize = mesh::GRID * mesh::GRID + 4 * mesh::GRID;

'''
open(p,'w').write(s.replace(mark,t+mark))
