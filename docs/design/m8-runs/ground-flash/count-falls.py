"""Adds the count of falls to a timing build's crates/vfs-terrain/src/lib.rs, by what comes out of the choosing only."""
p='crates/vfs-terrain/src/lib.rs'; t=open(p).read()
def s(a,b,n=1):
    global t
    assert t.count(a)==n,(t.count(a),a); t=t.replace(a,b)
s("    frame: u64,\n}\n\nimpl Terrain {","    frame: u64,\n    falls: Falls,\n}\n\n"+'''/// COUNTING: the nodes above the drawn ones, and above each cascade's casters, the frame before; when
/// each node was let go; the heights and pictures asked for so far.
#[derive(Default)]
struct Falls {
    above: [HashSet<TileKey>; 4],
    gone: HashMap<TileKey, u64>,
    heights: HashSet<TileKey>,
    pictures: HashSet<TileKey>,
}

impl Falls {
    fn above(nodes: impl IntoIterator<Item = TileKey>) -> HashSet<TileKey> {
        ancestors_of(&nodes.into_iter().map(|key| (key, 0)).collect())
    }
}

impl Terrain {''')
s("            frame: 0,","            frame: 0,\n            falls: Falls::default(),")
s('''        vfs_render::hitch::mark("prepare terrain/choosing");
''','''        vfs_render::hitch::mark("prepare terrain/choosing");
        let (mut gone, mut earlier, mut never, mut largest) = (0, 0, 0, MAX_ZOOM);
        for (key, pixels) in &visit.draws {
            if key.z < MAX_ZOOM && *pixels > SPLIT_PIXELS && self.falls.above[0].contains(key) {
                let missing: Vec<_> = children(*key).into_iter().filter(|c| !self.meshes.contains_key(c)).collect();
                let at = missing.iter().filter_map(|c| self.falls.gone.get(c)).max();
                match at { Some(at) if at + 1 >= self.frame => gone += 1, Some(_) => earlier += 1, None => never += 1 }
                largest = largest.min(key.z);
            }
        }
        if gone + earlier + never > 0 {
            vfs_render::hitch::count("largest fell, zoom", f64::from(largest));
        }
        vfs_render::hitch::count("camera fell, let go", f64::from(gone));
        vfs_render::hitch::count("camera fell, let go earlier", f64::from(earlier));
        vfs_render::hitch::count("camera fell, never built", f64::from(never));
        self.falls.above[0] = Falls::above(visit.draws.iter().map(|d| d.0));
        vfs_render::hitch::mark("-counting");
''')
s('''        vfs_render::hitch::mark("prepare terrain/heights wanted");
''','''        vfs_render::hitch::mark("prepare terrain/heights wanted");
        let new = elevation.iter().filter(|(key, _)| self.falls.heights.insert(*key)).count();
        vfs_render::hitch::count("heights first asked for", new as f64);
        let new = imagery_wanted.iter().filter(|(key, _)| self.falls.pictures.insert(*key)).count();
        vfs_render::hitch::count("pictures first asked for", new as f64);
        vfs_render::hitch::mark("-counting");
''')
s('''        let mut extra: HashMap<TileKey, u32> = HashMap::new();
''','''        vfs_render::hitch::mark("prepare terrain/shadow casters");
        let (mut gone, mut earlier, mut never, mut stale) = (0, 0, 0, 0);
        for (i, chosen) in selected.iter().enumerate() {
            for want in &chosen.wants {
                if parent(*want).is_some_and(|up| self.falls.above[i + 1].contains(&up)) {
                    if self.meshes.contains_key(want) {
                        stale += 1;
                    } else if let Some(at) = self.falls.gone.get(want) {
                        if at + 1 >= self.frame { gone += 1 } else { earlier += 1 }
                    } else {
                        never += 1;
                    }
                }
            }
            self.falls.above[i + 1] = Falls::above(chosen.receivers.iter().chain(&chosen.extras).copied());
        }
        vfs_render::hitch::count("shadows fell, let go", f64::from(gone));
        vfs_render::hitch::count("shadows fell, let go earlier", f64::from(earlier));
        vfs_render::hitch::count("shadows fell, never built", f64::from(never));
        vfs_render::hitch::count("shadows fell, stale", f64::from(stale));
        vfs_render::hitch::mark("-counting");
        let mut extra: HashMap<TileKey, u32> = HashMap::new();
''')
cell="last_used: Cell<u64>" in t
used="m.last_used.get()" if cell else "m.last_used"
s('''        vfs_render::hitch::mark("prepare terrain/sending");
''','''        vfs_render::hitch::mark("prepare terrain/sending");
        let used = self.meshes.values().filter(|m| %s + 1 >= self.frame).count();
        vfs_render::hitch::count("pieces in use", used as f64);
        vfs_render::hitch::count("pieces kept", self.meshes.len() as f64);
        vfs_render::hitch::mark("-counting");
''' % used)
import re
i=t.index("self.meshes.remove(&key);")
t=t[:i]+"self.falls.gone.insert(key, self.frame);\n                "+t[i:]
j=t.index("    fn draw_shadow(&self")
k=t.rindex("    }\n",0,j)
t=t[:k]+'        vfs_render::hitch::mark("prepare terrain/letting go");\n'+t[k:]
open(p,'w').write(t)
