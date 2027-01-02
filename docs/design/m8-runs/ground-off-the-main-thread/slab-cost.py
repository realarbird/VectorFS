# throwaway: what 32 pieces cost a frame, each with a buffer of its own or in slabs of 32 fed by wgpu's StagingBelt.
# usage: python3 slab-cost.py <tree>; cargo test -p vfs-terrain --lib throwaway -- --ignored --nocapture; git checkout -- crates
import sys
p=sys.argv[1]+'/crates/vfs-terrain/src/lib.rs'
s=open(p).read()
mark="    /// docs/design/m8-ground-pictures.md: a picture that arrives before its node is built is kept for it,\n"
assert s.count(mark)==1
t='''    #[test]
    #[ignore = "throwaway: pieces with buffers of their own, or in slabs"]
    fn throwaway_slabs() {
        use vfs_render::Capture;
        const BYTES: u64 = ((mesh::GRID * mesh::GRID + 4 * mesh::GRID) * size_of::<mesh::Vertex>()) as u64;
        const USAGE: wgpu::BufferUsages = wgpu::BufferUsages::VERTEX.union(wgpu::BufferUsages::COPY_DST);
        let Some(capture) = Capture::for_test(8, 8) else { panic!("no adapter") };
        let gpu = capture.gpu();
        let make = |size: u64| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: USAGE, mapped_at_creation: false });
        let vertices: Vec<Vec<u8>> = (0..32).map(|i| vec![i as u8; BYTES as usize]).collect();
        let mut seed = 1_u64;
        let mut next = move |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as usize) % n };
        let show = |name: &str, all: &[f64]| for part in all.chunks(all.len() / 4) {
            let mut v = part.to_vec(); v.sort_by(f64::total_cmp);
            println!("{name}: {:.3} ms in the middle, {:.3} in 99%, {:.3} at most", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]);
        };
        for live in [1_000_usize, 4_000] {
            println!("{live} pieces live, 32 replaced at random in each of 2,000 frames, by quarters of the run");
            let mut pieces: Vec<wgpu::Buffer> = (0..live).map(|_| make(BYTES)).collect();
            let mut all = Vec::new();
            for _ in 0..2_000 {
                let t = Instant::now();
                for v in &vertices {
                    let buffer = make(BYTES);
                    gpu.queue.write_buffer(&buffer, 0, v);
                    let at = next(live);
                    pieces[at] = buffer;
                }
                gpu.queue.submit([]);
                all.push(t.elapsed().as_secs_f64() * 1e3);
                std::thread::sleep(Duration::from_millis(1));
            }
            show("  a buffer each  ", &all);
            drop(pieces);
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();

            let slabs: Vec<wgpu::Buffer> = (0..live.div_ceil(32)).map(|_| make(32 * BYTES)).collect();
            let mut belt = wgpu::util::StagingBelt::new(gpu.device.clone(), 32 * BYTES);
            let mut all = Vec::new();
            let size = wgpu::BufferSize::new(BYTES).unwrap();
            for _ in 0..2_000 {
                let t = Instant::now();
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                for v in &vertices {
                    let at = next(live);
                    belt.write_buffer(&mut encoder, &slabs[at / 32], (at % 32) as u64 * BYTES, size).copy_from_slice(v);
                }
                belt.finish();
                gpu.queue.submit([encoder.finish()]);
                belt.recall();
                all.push(t.elapsed().as_secs_f64() * 1e3);
                std::thread::sleep(Duration::from_millis(1));
            }
            show("  in slabs of 32 ", &all);
        }
    }

'''
open(p,'w').write(s.replace(mark,t+mark))
