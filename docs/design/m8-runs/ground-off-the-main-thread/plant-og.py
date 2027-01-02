import subprocess,os,re,sys
T='/home/user/vfs-mrg'; L=T+'/crates/vfs-terrain/src/lib.rs'; B=T+'/crates/vfs-terrain/src/builder.rs'; W=T+'/crates/vfs-world/src/water_floors.rs'
plants=[
("1 put in with the count of the frame that takes it",L,"        for node in finished {\n","        for mut node in finished {\n            node.count = self.changes.count;\n"),
("2 dropped when the ground has changed",L,"        for node in finished {\n","        for node in finished {\n            if node.count != self.changes.count {\n                continue;\n            }\n"),
("3a what's under way isn't pending",B,"list.len() + usize::from(under_way.is_some()) + finished.len()","list.len() + finished.len()"),
("3b what's finished isn't pending",B,"list.len() + usize::from(under_way.is_some()) + finished.len()","list.len() + usize::from(under_way.is_some())"),
("4a what's under way is asked for again",B,"*under_way != Some(*key) && ",""),
("4b what's finished is asked for again",B," && finished.iter().all(|f| f.key != *key)",""),
("5 the list is added to",B,"        desk.ground = Some(ground);\n        desk.wanted.clear();\n","        desk.ground = Some(ground);\n"),
("6a the thread reads the floors themselves",L,"(Arc::clone(&self.surface), Arc::clone(&self.floors))","(Arc::clone(&self.surface), Arc::clone(&self.link.floors))"),
("6b the revision is read after the copy's lock",W,"        let revision = self.revision();\n        (Arc::new(Self { tiles: RwLock::new(tiles.clone()), revision: AtomicU64::new(revision) }), revision)","        let tiles = { let copy = tiles.clone(); drop(tiles); copy };\n        let revision = self.revision();\n        (Arc::new(Self { tiles: RwLock::new(tiles), revision: AtomicU64::new(revision) }), revision)"),
("7 nothing is built after a panic",L,"            self.builder = None;\n            self.builder_failed = true;\n        }\n        for","            self.builder_failed = true;\n        }\n        for"),
("8 last used in this frame",L,"self.put_in(gpu, node, self.frame - 1);","self.put_in(gpu, node, self.frame);"),
("9 the thread doesn't stop",B,"if desk.finished.len() < FINISHED { desk.wanted.pop_front() } else { None }","desk.wanted.pop_front()"),
("10 an older goes over a newer",L,"is_some_and(|mesh| mesh.built_at > count)","is_some_and(|_| false)"),
("11 a refused one is asked for again",L,".filter(|key| !self.refused.contains(key))",""),
("12 a quit waits for the thread",B,"        desk.stop = true;\n        desk.wanted.clear();\n","        desk.stop = true;\n        desk.wanted.clear();\n        while desk.under_way.is_some() {\n            desk = self.0.done.wait_timeout(desk, std::time::Duration::from_secs(1)).unwrap().0;\n            break;\n        }\n"),
("13 going back doesn't wait",B,"        while desk.under_way.is_some() {\n            desk = self.0.done.wait(desk).unwrap_or_else(|p| p.into_inner());\n        }\n",""),
]
env=dict(os.environ,CARGO_TARGET_DIR='/home/user/vfs-target/s5',CARGO_INCREMENTAL='0')
only=sys.argv[1:]
for name,f,a,b in plants:
    if only and name.split()[0] not in only: continue
    s=open(f).read(); 
    if s.count(a)!=1: print(name,'| NOT PLANTED, found',s.count(a)); continue
    open(f,'w').write(s.replace(a,b))
    try:
        r=subprocess.run(['cargo','test','--locked','-p','vfs-terrain','-p','vfs-world','--lib','--no-fail-fast','--','builder','water_floors'],cwd=T,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=400)
        out=r.stdout+r.stderr
        bad=sorted(set(re.findall(r'test (?:builder|water_floors)::tests::(\S+) \.\.\. FAILED',out)))
        print(name,'|','caught by '+', '.join(bad) if bad else ('DOES NOT COMPILE '+out[-600:] if 'could not compile' in out else 'NOT CAUGHT'),flush=True)
    except subprocess.TimeoutExpired: print(name,'| TIMED OUT',flush=True)
    finally:
        open(f,'w').write(s); os.utime(f)
