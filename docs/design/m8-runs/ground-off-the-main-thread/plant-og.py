import subprocess,os,re,sys
T='/home/user/vfs-gfit'; L=T+'/crates/vfs-terrain/src/lib.rs'; B=T+'/crates/vfs-terrain/src/builder.rs'; W=T+'/crates/vfs-world/src/water_floors.rs'
S=T+'/crates/vfs-terrain/src/slabs.rs'; G=T+'/crates/vfs-render/src/belt.rs'; R=T+'/crates/vfs-render/src/renderer.rs'
plants=[
("1 put in with the count of the frame that takes it",L,"        for node in finished {\n","        for mut node in finished {\n            node.count = self.changes.count;\n"),
("2 dropped when the ground has changed",L,"        for node in finished {\n","        for node in finished {\n            if node.count != self.changes.count {\n                continue;\n            }\n"),
("3a what's under way isn't pending",B,"list.len() + usize::from(under_way.is_some()) + finished.len()","list.len() + finished.len()"),
("3b what's finished isn't pending",B,"list.len() + usize::from(under_way.is_some()) + finished.len()","list.len() + usize::from(under_way.is_some())"),
("4a what's under way is asked for again",B,"*under_way != Some(*key) && ",""),
("4b what's finished is asked for again",B," && finished.iter().all(|f| f.key != *key)",""),
("5 the list is added to",B,"        let _old = std::mem::replace(wanted, list);\n","        wanted.extend(list);\n"),
("6a the thread reads the floors themselves",L,"(Arc::clone(&self.surface), Arc::clone(&self.floors))","(Arc::clone(&self.surface), Arc::clone(&self.link.floors))"),
("6b the revision is read after the copy's lock",W,"        let revision = self.revision();\n        (Arc::new(Self { tiles: RwLock::new(tiles.clone()), revision: AtomicU64::new(revision) }), revision)","        let tiles = { let copy = tiles.clone(); drop(tiles); copy };\n        let revision = self.revision();\n        (Arc::new(Self { tiles: RwLock::new(tiles), revision: AtomicU64::new(revision) }), revision)"),
("7 nothing is built after a panic",L,"            self.builder = None;\n            self.builder_failed = true;\n        }\n        for","            self.builder_failed = true;\n        }\n        for"),
("8 last used in this frame",L,"self.put_in(gpu, node, self.frame - 1);","self.put_in(gpu, node, self.frame);"),
("9 the thread doesn't stop",B,"if desk.finished.len() < FINISHED { desk.wanted.pop_front() } else { None }","desk.wanted.pop_front()"),
# Revision 1
("14 the frame waits at the lock",B,"        match self.desk.try_lock() {\n            Ok(desk) => Some(desk),\n            Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),\n            Err(TryLockError::WouldBlock) => None,\n        }\n","        Some(self.desk())\n"),
("15 a taken lock counts as nothing pending",B,"else { return list.len().max(1) };","else { return 0 };"),
("15b as what's in the list",B,"else { return list.len().max(1) };","else { return list.len() };"),
("16 woken in every frame",B,"let wake = *waiting && (build || !left.is_empty());","let wake = true;"),
("17a never woken when there's room again",B,"let wake = desk.waiting && !taken.0.is_empty() && !desk.wanted.is_empty();","let wake = false;"),
("17b nor by the new list",B,"let wake = *waiting && (build || !left.is_empty());","let wake = *waiting && !left.is_empty();"),
("17c nor by it while something is finished",B,"let build = !list.is_empty() && finished.len() < FINISHED;","let build = !list.is_empty() && finished.is_empty();"),
("18 the frame frees the old ground",B,"left.extend(from.take_if(|old| !same(old)));","drop(from.take_if(|old| !same(old)));"),
("18b nobody is woken to free it",B,"(build || !left.is_empty())","build"),
# Revision 2
("24 a place is given twice",S,"fetch_or(1 << at, Relaxed)","fetch_or(1 << at & !2, Relaxed)"),
("25 the place beside goes free too",S,"!(1 << self.at)","!(3 << self.at)"),
("26 the emptiest slab, not the fullest",S,"with_room.max_by_key(","with_room.min_by_key("),
("27a empty slabs are kept",S,"            has_some || empty == 1\n","            has_some || empty > 0\n"),
("27b none is kept",S,"            has_some || empty == 1\n","            has_some\n"),
("28 the copies come after the passes",R,None,None),
("29 written to the place beside",L,"mesh.place.buffer(), mesh.place.offset()","mesh.place.buffer(), (mesh.place.offset() + slabs::NODE_BYTES) % (32 * slabs::NODE_BYTES)"),
("30 the points are kept after they've gone up",L,"std::mem::take(&mut mesh.points)","mesh.points.clone()"),
("31 the belt isn't handed back",G,"self.belt.finish_and_recall_on_submit(encoder);","let _ = encoder;\n        self.belt.finish();"),
("32 a prepared frame's points are forgotten",L,"        self.take_finished(gpu);\n","        self.to_go_up.clear();\n        self.take_finished(gpu);\n"),
("33a the camera draws from the slab's first place",L,"mesh.place.points());\n            pass.draw_indexed(0..self.index_count","mesh.place.buffer().slice(..));\n            pass.draw_indexed(0..self.index_count"),
("33b the shadows do",L,"mesh.place.points());\n                pass.draw_indexed(0..count","mesh.place.buffer().slice(..));\n                pass.draw_indexed(0..count"),
("34 the belt keeps a big frame's buffers",G,"> KEPT * BELT_BUFFER","> u64::MAX - KEPT * BELT_BUFFER"),
("35 a new slab for every node",S,"slab.taken() != u32::MAX)","slab.taken() == 0)"),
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
    if a is None:
        up='        for pass in self.passes.iter_mut().flatten() {\n            pass.upload(&mut encoder, &mut self.belt);\n        }\n        self.belt.hand_in(&encoder);\n'
        end='        gpu.queue.submit([encoder.finish()]);\n'
        assert s.count(up)==1 and s.count(end)==1
        open(f,'w').write(s.replace(up,'').replace(end,up+end))
    elif s.count(a)!=1: print(name,'| NOT PLANTED, found',s.count(a)); continue
    else: open(f,'w').write(s.replace(a,b))
    try:
        r=subprocess.run(['cargo','test','--locked','-p','vfs-terrain','-p','vfs-world','--lib','--no-fail-fast','--','builder','water_floors','slabs'],cwd=T,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=400)
        out=r.stdout+r.stderr
        bad=sorted(set(re.findall(r'test (?:builder|water_floors|slabs)::tests::(\S+) \.\.\. FAILED',out)))
        print(name,'|','caught by '+', '.join(bad) if bad else ('DOES NOT COMPILE '+out[-600:] if 'could not compile' in out else 'NOT CAUGHT'),flush=True)
    except subprocess.TimeoutExpired: print(name,'| TIMED OUT',flush=True)
    finally:
        open(f,'w').write(s); os.utime(f)
