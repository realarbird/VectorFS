# The planted bugs of m8-small-uploads.md. Each is put in, the drawing crates' tests that look for it run, and it's taken out.
import subprocess,os,re,sys
T=os.environ.get('VFS_TREE','/home/user/vfs-mrg'); C=T+'/crates/'
G=C+'vfs-render/src/gpu.rs'; B=C+'vfs-render/src/belt.rs'
R=['-p','vfs-render','--test','writes']; L=['--lib','--','builder','slabs']
each=[('1 the frame goes in before its writes',G,"written.into_iter().chain(commands)","commands.into_iter().chain(written)"),
("2 the writes don't go in",G,"written.into_iter().chain(commands)","{\n            drop(written);\n            commands\n        }"),
("3 the belt isn't handed back",B,"self.belt.finish_and_recall_on_submit(encoder);","let _ = encoder;\n        self.belt.finish();"),
('4a smoothing makes a buffer',C+'vfs-render/src/taa.rs',"gpu.write(&self.uniform","gpu.queue.write_buffer(&self.uniform"),
('4b the clouds do',C+'vfs-render/src/clouds.rs',"        self.frame = (self.frame + 1) % 1024;\n        gpu.write(","        self.frame = (self.frame + 1) % 1024;\n        gpu.queue.write_buffer("),
("4c the ground's draw list does",C+'vfs-terrain/src/lib.rs',"gpu.write(&self.buffer","gpu.queue.write_buffer(&self.buffer"),
("4d the cockpit's does",C+'vfs-model/src/pass.rs',"gpu.write(&self.draw_uniform_buffer","gpu.queue.write_buffer(&self.draw_uniform_buffer"),
("4e the buildings' does",C+'vfs-scenery/src/pass.rs',"gpu.write(&self.draw_buffer","gpu.queue.write_buffer(&self.draw_buffer"),
("4f the runways' lights do",C+'vfs-airport/src/lib.rs',"gpu.write(&mesh.instances","gpu.queue.write_buffer(&mesh.instances"),
('5 the offset is left out',G,"belt.write(encoder, target, offset, bytes);","belt.write(encoder, target, offset * 0, bytes);"),
('6 only the last write is kept',G,"encoder.get_or_insert_with(|| {","encoder.take();\n        let encoder = encoder.get_or_insert_with(|| {"),
('7 a place is written to beside',C+'vfs-terrain/src/lib.rs',"gpu.write(place.buffer(), place.offset()","gpu.write(place.buffer(), (place.offset() + slabs::NODE_BYTES) % (32 * slabs::NODE_BYTES)")]
run={'4d':['-p','vfs-model','--lib','--','the_aircraft_shadows_the_ground'],'4e':['-p','vfs-scenery','--lib','--','wind_ripples_water'],'4f':['-p','vfs-airport','--test','background_build']}
env=dict(os.environ,CARGO_TARGET_DIR='/home/user/vfs-target/s5',CARGO_INCREMENTAL='0')
def cargo(a):
    r=subprocess.run(['cargo','test','--locked']+a,cwd=T,env=env,stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=900); return r.stdout+r.stderr
for name,f,a,b in each:
    key=name.split()[0]
    if sys.argv[1:] and key not in sys.argv[1:]: continue
    s=open(f).read()
    if s.count(a)!=1: print(name,'| NOT PLANTED, found',s.count(a)); continue
    if key=='6': b="*encoder = None;\n        let encoder = encoder.get_or_insert_with(|| {"; a="let encoder = encoder.get_or_insert_with(|| {"
    open(f,'w').write(s.replace(a,b))
    try:
        out=cargo(run[key]) if key in run else ('' if f.startswith(C+'vfs-terrain') else cargo(['-p','vfs-render','--test','writes']))+cargo(['-p','vfs-terrain']+L)
        bad=sorted(set(re.findall(r'test (?:\w+::)*(\S+) \.\.\. FAILED',out)))
        print(name,'|','caught by '+', '.join(bad) if bad else ('DOES NOT COMPILE '+out[-700:] if 'could not compile' in out else 'NOT CAUGHT'),flush=True)
    except subprocess.TimeoutExpired: print(name,'| TIMED OUT',flush=True)
    finally: open(f,'w').write(s); os.utime(f)
