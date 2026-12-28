"""plant.py LIB OUT-DIR RULE4?: each planted bug, and the tests that fail with it."""
import subprocess, sys, os
lib, rule4 = "crates/vfs-terrain/src/lib.rs", sys.argv[1] == "4"
good = open(lib).read()
def swap(a, b, n=1):
    assert good.count(a) == n, (good.count(a), a)
    return good.replace(a, b)
bugs = {
 "none": good,
 "1 by age alone, as before": swap("                built[up].1 = built[up].1.max(built[last].1);\n", "                let _ = up;\n"),
 "0 only the drawn nodes marked, as before (in the test's stand)": swap("self.built.get(&key).inspect(|used| used.set(self.frame)).is_some()", "self.built.contains_key(&key)").replace("            replaced = ancestors_of(&drawn);\n", "            replaced = ancestors_of(&drawn);\n            drawn.keys().for_each(|key| stand.built[key].set(frame));\n"),
 "1b by age alone, the coarser first": swap("(used, Reverse(key.z), key)", "(used, Reverse(18 - key.z), key)"),
 "1c one used last frame goes": swap("used + 2 < frame)", "used < frame)"),
 "1d the walk's order leaves out the column": swap("(spread(key.x) | spread(key.y) << 1, key.z)", "(spread(key.y) << 1, key.z)"),
 "1e one too few goes": swap("old.truncate(excess);", "old.truncate(excess.saturating_sub(1));"),
 "2 the nodes beside aren't marked by the terrain": swap("self.meshes.get(&key).inspect(|mesh| mesh.last_used.set(self.frame)).is_some()", "self.meshes.contains_key(&key)"),
 "3 the shadows' nodes aren't marked by the terrain": swap("let mesh = self.meshes.get(&key).inspect(|mesh| mesh.last_used.set(self.frame));", "let mesh = self.meshes.get(&key);"),
}
if rule4:
    bugs["4 one out of sight may be missing, as before"] = swap("if children.iter().all(|(_, built)| *built) {", "if children.iter().all(|(c, built)| *built || { let (m, r) = Terrain::bounds_between(*c, ANY_HEIGHT); !camera.sees(m, r) }) {")
try:
    for name, text in bugs.items():
        open(lib, "w").write(text)
        r = subprocess.run("cargo test --release --locked -p vfs-terrain --lib -- no_node_is_let_go the_ground_never_falls asking_for_a_built".split(), capture_output=True, text=True)
        out = r.stdout + r.stderr
        failed = sorted({l.split()[1].split("::")[-1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")})
        print(f"{name}: {'compile error ' + out[-600:] if 'could not compile' in out else failed or 'passes'}", flush=True)
finally:
    open(lib, "w").write(good)
