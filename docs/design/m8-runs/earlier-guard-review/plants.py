import subprocess,re,os
T='/home/user/vfs-mrg/'; F=T+'crates/vfs-sim/src/autopilot.rs'
env=dict(os.environ,CARGO_INCREMENTAL='0',CARGO_TARGET_DIR='/home/user/vfs-target/s5')
src=open(F).read()
P=[
('0. nothing planted',None,None),
('1. the smoothed angle may go under zero, so it starts late','self.past = max(0.0, self.past + (past - self.past) * min(1.0, dt / PAST_FOLLOWS_S));','self.past += (past - self.past) * min(1.0, dt / PAST_FOLLOWS_S);'),
('2. not all of it to the last bit','if added >= room { full } else { throttle + self.throttle }','throttle + self.throttle'),
('3. more is kept than there was room for','self.throttle = clamp(added, 0.0, room);','self.throttle = max(added, 0.0);'),
('4. the throttle stays at its stop once the ceiling has held','let asked = if holds { room } else { self.past * strength };','let asked = if holds || self.throttle >= 0.5 * room && self.past > 0.0 { room } else { self.past * strength };'),
('5. the ceiling stays when ALT goes off','let ceiled = newest && vertical;\n        if !ceiled {','let ceiled = newest && vertical;\n        if !newest {'),
('6. the ceiling lifts with power in hand: never comes up in the law','let now = last + dt * if spent { rate } else { max(rate, CEILING_LIFTS) };','assert!(spent || ADDED_OVER.get() == Some(0.0) || std::thread::current().name().is_some_and(|n| n.contains("the_ceiling_comes_down")), "lifts");\n        let now = last + dt * if spent { rate } else { max(rate, CEILING_LIFTS) };'),
]
try:
    for name,a,b in P:
        s=src
        if a:
            assert s.count(a)==1,(name,s.count(a)); s=s.replace(a,b)
        open(F,'w').write(s)
        r=subprocess.run(['cargo','test','--locked','--release','-p','vfs-sim','--lib','--','autopilot::','slow_speed::'],cwd=T,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True)
        out=r.stdout+r.stderr
        failed=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',out,re.M)))
        res=re.search(r'test result:.*',out)
        print(name,'->',', '.join(f.split('::')[-1] for f in failed) or 'none fail','|',res[0][:70] if res else out[-600:],flush=True)
finally:
    open(F,'w').write(src)
