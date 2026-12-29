"""Plants one bug in when a piece is compared with the ground (docs/design/m8-ground-pieces.md). usage: plant-compare.py N"""
import sys
L="crates/vfs-terrain/src/lib.rs"
P=[
("never compared again","if last < self.changes.count && !mesh.outdated.get() {","if last < self.changes.count && self.frame == u64::MAX {"),
("compared only once after it's built","mesh.compared.replace(self.changes.count);","mesh.compared.replace(u64::MAX);"),
("the runways' number forgotten","last < self.changes.runways\n                    || last","last"),
("the water's floors forgotten","last < self.changes.floors && floors_moved()","last < self.changes.floors && floors_moved() && self.frame == u64::MAX"),
("compared, but the answer not kept","let last = mesh.compared.replace(self.changes.count);","let last = mesh.compared.replace(self.changes.count);\n        mesh.outdated.set(false);"),
("the snapshot taken again in the middle of a frame","mesh::outdated(&self.surface, key, &mesh.sources)\n                    ||","mesh::outdated(&self.link.world.snapshot(), key, &mesh.sources)\n                    ||"),
("water alone isn't a change","self.changes.count = self.changes.elevation.max(self.changes.floors);","self.changes.count = self.changes.elevation;"),
("one built now counts as never compared","compared: Cell::new(self.changes.count),","compared: Cell::new(0),"),
]
n=int(sys.argv[1]); name,a,b=P[n-1]; t=open(L).read()
if t.count(a)!=1: print(f"{n}. {name}: NOT PLANTED ({t.count(a)})"); sys.exit(1)
open(L,"w").write(t.replace(a,b)); print(f"{n}. {name}: ",end="",flush=True)
