import subprocess,os,re,sys
T='/home/user/vfs-s5'
W=T+'/crates/vfs-world/src/pavement'
E=W+'/edges.rs'; P=T+'/crates/vfs-world/src/pavement.rs'; X=T+'/crates/vfs-airport/src/geometry/taxiways.rs'
world=['cargo','test','--release','--locked','-p','vfs-world','--lib','--','pavement::edges','gate_7_the_index']
air=['cargo','test','--release','--locked','-p','vfs-airport','--lib','--','geometry::taxiways']
bugs=[
 ('the box a meter too small',E,"let out = |i: usize| (self.lo[i] - p[i]).max(p[i] - self.hi[i]).max(0.0);","let out = |i: usize| (self.lo[i] + 1.0 - p[i]).max(p[i] - self.hi[i] + 1.0).max(0.0);",world),
 ('the micrometer with the wrong sign',E,"(out(0), out(1), reach + SLACK)","(out(0), out(1), reach - SLACK)",world),
 ("a group's last edge left out",E,"&self.points[from..=(from + GROUP).min(edges)]","&self.points[from..=(from + GROUP - 1).min(edges)]",world),
 ('a group to the right skipped in the count',E,"p[0] > b.hi[0] + SLACK;","p[0] > b.hi[0] + SLACK || p[0] < b.lo[0];",world),
 ('the holes not counted',E,"if rings[0].holds(p) && !rings[1..].iter().any(|r| r.holds(p)) {","if rings[0].holds(p) {",world),
 ('the search ended at ten meters',P,"                    if d <= 0.0 {\n                        break;","                    if d <= 10.0 {\n                        break;",world),
 ("the lights' grid looks in its own square only",X,"(x - 1..=x + 1)\n            .flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]))","(x..=x)\n            .flat_map(|x| (y..=y).map(move |y| [x, y]))",air),
 ('a light by a runway kept',X,"if unlit || runways.near(p, RUNWAY_CLEARANCE) || lights.near(p) {","if unlit || lights.near(p) {",air),
]
env=dict(os.environ)
for name,f,a,b,cmd in bugs:
    s=open(f).read()
    if s.count(a)!=1: print('DID NOT FIT',name,s.count(a)); continue
    open(f,'w').write(s.replace(a,b))
    try:
        r=subprocess.run(cmd,cwd=T,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True)
    finally:
        open(f,'w').write(s)
    failed=sorted(set(re.findall(r'^    (\S+)$',r.stdout,re.M)))
    built='test result' in r.stdout
    print(('CAUGHT' if failed else 'MISSED') if built else 'DID NOT BUILD',name,failed or r.stderr[-300:] if not built else failed,flush=True)
