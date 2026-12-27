import subprocess,re
f="crates/vfs-airport/src/kit_procedural.rs"; s=open(f).read()
P=[("as it is",None,None),
("1 the box without an outline's last corner","for &(lat, lon) in ring {","for &(lat, lon) in &ring[..ring.len().saturating_sub(1)] {"),
("2 the tiles not in order","        groups.sort_by(|a, b| a.0.total_cmp(&b.0));\n",""),
("3 the buildings' box for the water","(tile.water().iter().collect::<Vec<_>>(), tile.wet)","(tile.water().iter().collect::<Vec<_>>(), tile.built)"),
("4 the 10 m left out of the reach","let reach = around.radius + FIXTURE_WATER_CLEARANCE_M;","let reach = around.radius;"),
("5 water all round with no shore near is dry","            inside\n        })","            inside && false\n        })"),
("6 the bound without the radii","self.between_centres(other) + self.radius + other.radius","self.between_centres(other)"),
("7 stops at a tile as soon as it's as far as the nearest circle","if apart > min_d + 1e-3 {","if apart + 2.0 * around.radius > min_d {"),
("8 the box's far side only","(self.low[axis] - at).max(at - self.high[axis]).max(0.0)","(self.low[axis] - at).max(0.0).max(self.low[axis] - at)"),
("9 a far tile's water taken by its south side only","&& group.high[0] >= west && group.low[1] <= north","&& group.low[0] >= west && group.low[1] <= north"),
]
for name,a,b in P:
    if a:
        assert s.count(a)==1,(name,s.count(a)); open(f,"w").write(s.replace(a,b))
    try:
        p=subprocess.run(["cargo","test","--release","--locked","-p","vfs-airport","--lib","--","kit"],capture_output=True,text=True); t=p.stdout+p.stderr
        print(name,"|",p.returncode,re.findall(r"^test (\S+) \.\.\. FAILED",t,re.M),re.findall(r"^error.*",t,re.M)[:1] if "could not compile" in t else "",flush=True)
    finally: open(f,"w").write(s)
