"""Plants one bug in the kept bounds (docs/design/m8-kept-bounds.md). usage: plant-bounds.py N"""
import sys
L="crates/vfs-terrain/src/lib.rs"
P=[
("a piece built again keeps its old bounds","bounds: Self::bounds_between(key, (f64::from(built.min_height), f64::from(built.max_height))),","bounds: self.meshes.get(&key).map_or_else(|| Self::bounds_between(key, (f64::from(built.min_height), f64::from(built.max_height))), |old| old.bounds),"),
("a caster that's out of date uses its own bounds","if current { pieces.bounds(key) } else { pieces.widest(key) };","if pieces.built(key) { pieces.bounds(key) } else { pieces.widest(key) };"),
("so does a piece in view","if pieces.current(key) { bounds } else { pieces.widest(key) };","if pieces.built(key) { bounds } else { pieces.widest(key) };"),
("the airport changes and no piece is marked","                self.changes.runways = next;\n",""),
("a tile comes under the plain and the piece isn't marked","|| last < self.changes.elevation && mesh::outdated(&self.surface, key, &mesh.sources)","|| false && mesh::outdated(&self.surface, key, &mesh.sources)"),
("the map gives a neighbour's bounds","*wide.entry(key).or_insert_with(","*wide.entry(TileKey { x: key.x & !1, ..key }).or_insert_with("),
("the map is never emptied","            wide.clear();\n",""),
]
n=int(sys.argv[1]); name,a,b=P[n-1]; t=open(L).read()
assert t.count(a)==1,(t.count(a),a); open(L,"w").write(t.replace(a,b)); print(f"{n}. {name}:",end=" ",flush=True)
