import subprocess,sys,re
S='SCRATCH/'; T=S+'tree-p/'; P=T+'crates/vfs-sim/src/autopilot.rs'
good=open(P).read()
def put(*pairs):
    t=good
    for a,b in pairs:
        assert t.count(a)==1,(t.count(a),a); t=t.replace(a,b)
    return t
PL=[
('none',[]),
('no throttle added',[("const ADDED: f64 = 0.2 / DEG;","const ADDED: f64 = 0.0;")]),
('three times as strong',[("const ADDED: f64 = 0.2 / DEG;","const ADDED: f64 = 0.6 / DEG;")]),
('not smoothed',[("const PAST_FOLLOWS_S: f64 = 1.0;","const PAST_FOLLOWS_S: f64 = 0.001;")]),
('taken back at once',[("const TAKEN_BACK: f64 = 0.1;","const TAKEN_BACK: f64 = 1000.0;")]),
('not held at the stop while the ceiling holds',[("let asked = if holds { room } else { self.past * strength };","let asked = if holds && false { room } else { self.past * strength };")]),
('added inside the limit too',[("output.throttle = self.added.onto(output.throttle, full, past(s), holds, dt);","output.throttle = self.added.onto(output.throttle, full, past(s) + DEG, holds, dt);")]),
('added on law 2',[("            if newest {\n                let holds","            if self.law.follows() {\n                let holds")]),
('added with SPD off',[("        if command.throttle_hold {\n            let throttle = self.speed","        if newest && !command.throttle_hold {\n            output.throttle = self.added.onto(output.throttle, full, past(s), false, dt);\n        }\n        if command.throttle_hold {\n            let throttle = self.speed"),("            self.slowest = Slowest::default();\n            self.added = Added::default();\n            command.airspeed","            self.slowest = Slowest::default();\n            command.airspeed")]),
('kept with SPD off',[("            self.slowest = Slowest::default();\n            self.added = Added::default();\n            command.airspeed","            self.slowest = Slowest::default();\n            command.airspeed")]),
('kept over a switch-off',[("        self.slowest = Slowest::default();\n        self.added = Added::default();\n        self.ceiling = Ceiling::default();\n        self.calm = 0.0;\n    }","        self.slowest = Slowest::default();\n        self.ceiling = Ceiling::default();\n        self.calm = 0.0;\n    }"),("            self.slowest = Slowest::default();\n            self.added = Added::default();\n            self.ceiling = Ceiling::default();\n            self.calm = 0.0;\n            self.active = true;","            self.slowest = Slowest::default();\n            self.ceiling = Ceiling::default();\n            self.calm = 0.0;\n            self.active = true;")]),
]
PL.append(("calmer with SPD on whatever the throttle",[("newest && if command.throttle_hold { self.ceiling.0.is_some() } else { past(s) > -AT_WORK };","newest && past(s) > -AT_WORK;")]))
only=sys.argv[1:]
for name,pairs in PL:
    if only and not any(o in name for o in only): continue
    open(P,'w').write(put(*pairs))
    r=subprocess.run(f"source scripts/env.sh claude3 >/dev/null; export CARGO_TARGET_DIR=REPO/.cache/runtime/target/claude3-p CARGO_INCREMENTAL=0; timeout 1500 nice -n 2 cargo test -p vfs-sim --lib -j 3 -- --test-threads 3 autopilot::tests slow_speed law_s_flight holds_its_altitude 2>&1",shell=True,executable='/bin/bash',cwd=T,capture_output=True,text=True).stdout
    failed=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',r,re.M))); ok=len(re.findall(r'^test \S+ \.\.\. ok',r,re.M))
    err=re.findall(r'^error.*',r,re.M)[:2] if not failed and not ok else ''
    print(f"{name}: {len(failed)} fail, {ok} pass {err}",*('\n    '+f.split('::',1)[1] for f in failed),flush=True)
open(P,'w').write(good)
