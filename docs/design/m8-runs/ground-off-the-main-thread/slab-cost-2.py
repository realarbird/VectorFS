# throwaway: as slab-cost.py, but with points that another thread has just written, and split into its parts.
# usage: python3 slab-cost-2.py <tree>; cargo test -p vfs-terrain --lib throwaway -- --ignored --nocapture; git checkout -- crates
import sys
p=sys.argv[1]+'/crates/vfs-terrain/src/lib.rs'
s=open(p).read()
mark="    /// docs/design/m8-ground-pictures.md: a picture that arrives before its node is built is kept for it,\n"
assert s.count(mark)==1
t='''    #[test]
    #[ignore = "throwaway: pieces with buffers of their own, or in slabs"]
    fn throwaway_slabs_2() {
        use vfs_render::Capture;
        const BYTES: u64 = ((mesh::GRID * mesh::GRID + 4 * mesh::GRID) * size_of::<mesh::Vertex>()) as u64;
        const USAGE: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);
        let Some(capture) = Capture::for_test(8, 8) else { panic!("no adapter") };
        let gpu = capture.gpu();
        let make = |size: u64| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: USAGE, mapped_at_creation: false });
        let vertices: Vec<Vec<u8>> = Vec::new();
        let mut seed = 1_u64;
        let mut next = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as usize) % n };
        let show = |name: &str, all: &[f64]| for part in all.chunks(all.len() / 2) {
            let mut v = part.to_vec(); v.sort_by(f64::total_cmp);
            println!("{name}: {:.3} ms in the middle, {:.3} in 99%, {:.3} at most", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]);
        };
        drop(vertices);
        let live = 4_000_usize;
        for recycled in [false, true] {
            // Each frame's points are written by another thread just before, in new memory or in what came back.
            let (to_build, builds) = std::sync::mpsc::channel::<Vec<Vec<u8>>>();
            let (to_frame, done) = std::sync::mpsc::channel::<Vec<Vec<u8>>>();
            let builder = std::thread::spawn(move || {
                let mut at = 0_u8;
                while let Ok(mut old) = builds.recv() {
                    old.resize_with(32, Vec::new);
                    for v in &mut old {
                        at = at.wrapping_add(1);
                        v.clear();
                        v.extend((0..BYTES).map(|i| (i as u8) ^ at));
                    }
                    if to_frame.send(old).is_err() { break }
                }
            });
            to_build.send(Vec::new()).unwrap();
            let slabs: Vec<wgpu::Buffer> = (0..live.div_ceil(32)).map(|_| make(32 * BYTES)).collect();
            let mut belt = wgpu::util::StagingBelt::new(gpu.device.clone(), 32 * BYTES);
            let size = wgpu::BufferSize::new(BYTES).unwrap();
            let (mut copy, mut over, mut free, mut all) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
            for _ in 0..2_000 {
                let points = done.recv().unwrap();
                let start = Instant::now();
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                for v in &points {
                    let at = next(live);
                    belt.write_buffer(&mut encoder, &slabs[at / 32], (at % 32) as u64 * BYTES, size).copy_from_slice(v);
                }
                copy.push(ms(start));
                let t = Instant::now();
                belt.finish();
                gpu.queue.submit([encoder.finish()]);
                belt.recall();
                over.push(ms(t));
                let t = Instant::now();
                let back = if recycled { points } else { drop(points); Vec::new() };
                to_build.send(back).unwrap();
                free.push(ms(t));
                all.push(ms(start));
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("the points' memory {}", if recycled { "goes back to the thread" } else { "is freed by the frame" });
            show("  copied    ", &copy); show("  handed in ", &over); show("  freed     ", &free); show("  in all    ", &all);
            drop(to_build);
            builder.join().unwrap();
        }
    }

'''
open(p,'w').write(s.replace(mark,t+mark))
