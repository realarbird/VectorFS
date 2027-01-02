# KB1 and KB3 (docs/design/m8-kept-bounds.md): each kept bound against a fresh one, and the lists chosen with both, in every frame. Throwaway.
p="crates/vfs-terrain/src/lib.rs"; t=open(p).read()
def r(a,b,n=1):
    global t
    assert t.count(a)==n,(t.count(a),a[:90]); t=t.replace(a,b)
r('''impl Pieces for Terrain {
''','''/// What the comparing build counted: bounds compared, bounds that differ, lists compared, lists that differ.
static COMPARED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
fn compared(kept: (DVec3, f64), fresh: (DVec3, f64), what: &str, key: TileKey) {
    COMPARED[0].fetch_add(1, Ordering::Relaxed);
    let bits = |b: (DVec3, f64)| [b.0.x, b.0.y, b.0.z, b.1].map(f64::to_bits);
    if bits(kept) != bits(fresh) && COMPARED[1].fetch_add(1, Ordering::Relaxed) < 20 {
        println!("COMPARE: {what} {key:?}: kept {kept:?}, fresh {fresh:?}");
    }
}
fn same_list(same: bool, what: &str, frame: u64) {
    COMPARED[2].fetch_add(1, Ordering::Relaxed);
    if !same && COMPARED[3].fetch_add(1, Ordering::Relaxed) < 20 {
        println!("COMPARE: {what} differ in frame {frame}");
    }
}

/// The terrain with every bound worked out when it's asked for, as before they were kept.
struct Fresh<'a>(&'a Terrain);
impl Pieces for Fresh<'_> {
    fn built(&self, key: TileKey) -> bool {
        self.0.built(key)
    }
    fn current(&self, key: TileKey) -> bool {
        self.0.current(key)
    }
    fn bounds(&self, key: TileKey) -> (DVec3, f64) {
        Terrain::bounds_between(key, self.0.height_range(key))
    }
}

impl Pieces for Terrain {
''')
r('''        mesh.bounds
    }
''','''        compared(mesh.bounds, Self::bounds_between(key, self.height_range(key)), "own", key);
        mesh.bounds
    }
''')
r('''        debug_assert_eq!(bounds, Self::bounds_between(key, ANY_HEIGHT), "{key:?}");
        bounds
''','''        compared(bounds, Self::bounds_between(key, ANY_HEIGHT), "widest", key);
        bounds
''')
r('''            self::visit(self, root, &camera, &mut visit);
        }
''','''            self::visit(self, root, &camera, &mut visit);
        }
        let mut fresh = Visit::default();
        for root in roots() {
            self::visit(&Fresh(self), root, &camera, &mut fresh);
        }
        same_list(visit.draws == fresh.draws, "draws", self.frame);
        same_list(visit.builds == fresh.builds, "builds", self.frame);
        same_list(visit.beside == fresh.beside, "beside", self.frame);
        same_list(visit.waiting == fresh.waiting, "waiting", self.frame);
        if self.frame.is_multiple_of(200) {
            let all: Vec<u64> = COMPARED.iter().map(|n| n.load(Ordering::Relaxed)).collect();
            println!("COMPARED: frame {}, bounds {} of which {} differ, lists {} of which {} differ; wide kept {}, nodes {}", self.frame, all[0], all[1], all[2], all[3], self.wide.borrow().len(), self.meshes.len());
        }
''')
a="        let node = |key: TileKey| caster_node(self, key);\n        let selected: Vec<SelectedCasters> = (0..3)\n"
i=t.index(a); j=t.index("            .collect();\n",i)+len("            .collect();\n"); body=t[i+len("        let node = |key: TileKey| caster_node(self, key);\n"):j]
t=t[:j]+"        let node = |key: TileKey| caster_node(&Fresh(self), key);\n"+body.replace("let selected:","let again:")+'        for (one, other) in selected.iter().zip(&again) {\n            same_list(one.receivers == other.receivers && one.extras == other.extras && one.wants == other.wants, "casters", self.frame);\n        }\n'+t[j:]
open(p,"w").write(t)
