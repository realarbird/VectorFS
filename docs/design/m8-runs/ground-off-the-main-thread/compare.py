# throwaway: each node that comes from the thread is built again in the frame, from the same ground, and compared to the bit
def r(p,a,b):
    s=open(p).read(); assert s.count(a)==1,(p,s.count(a),a[:70]); open(p,'w').write(s.replace(a,b))
B='crates/vfs-terrain/src/builder.rs'; L='crates/vfs-terrain/src/lib.rs'
r(B,"    pub built: Result<Built, WorldError>,\n","    pub built: Result<Built, WorldError>,\n    pub ground: Option<Ground>,\n")
r(B,"        // Before it's handed over, so that an old surface isn't kept for nothing.\n        drop(ground);\n","")
r(B,"                    built,\n","                    built,\n                    ground: Some(ground),\n")
r(L,"                count,\n                built,\n                #[cfg(debug_assertions)]\n                runways,\n            },\n            self.frame,","                count,\n                built,\n                ground: None,\n                #[cfg(debug_assertions)]\n                runways,\n            },\n            self.frame,")
r(L,"        for node in finished {\n","        for node in finished {\n            og1(&node);\n")
r(L,"            in_background: AtomicBool::new(false),\n","            in_background: AtomicBool::new(std::env::var_os(\"VFS_OG_THREAD\").is_some()),\n")
s=open(L).read()
s+='''
fn og1(node: &Finished) {
    static SEEN: Mutex<BTreeMap<u8, [usize; 4]>> = Mutex::new(BTreeMap::new());
    if std::env::var_os("VFS_OG_COMPARE").is_none() {
        return;
    }
    let (ground, there) = (node.ground.as_ref().unwrap(), node.built.as_ref().unwrap());
    let here = mesh::build(&ground.surface, &ground.floors, node.key).unwrap();
    let bits = |b: &mesh::Built| {
        let v: Vec<u8> = bytemuck::cast_slice(&b.vertices).to_vec();
        let h = [b.min_height, b.max_height, b.coarse_error].map(f32::to_bits);
        (v, b.centre.to_array().map(f64::to_bits), h, b.sources, b.floors.clone())
    };
    let mut seen = SEEN.lock().unwrap();
    let row = seen.entry(node.key.z).or_default();
    row[0] += 1;
    row[1] += usize::from(bits(&here) != bits(there));
    row[2] += usize::from(there.floors.iter().any(|(_, hash)| hash.is_some()));
    row[3] += usize::from(ground.surface.has_pavement());
    let all: usize = seen.values().map(|r| r[0]).sum();
    if all.is_multiple_of(200) {
        println!("og1: {all} nodes; zoom: [nodes, different, with water, with pavement] {seen:?}");
    }
}
'''
open(L,'w').write(s)
