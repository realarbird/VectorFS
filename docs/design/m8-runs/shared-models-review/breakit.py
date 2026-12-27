"""Tries to break restore.py and pack-assets.py at 4dc829e5, on small made-up archives."""
import importlib.util, io, json, os, shutil, sys, tarfile, tempfile, hashlib, subprocess, signal, time
from pathlib import Path
from unittest import mock
R=Path(sys.argv[1])
def load(n,p):
    s=importlib.util.spec_from_file_location(n,R/p); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
restore=load("r","scripts/cloud/restore.py"); pack=load("p","scripts/cloud/pack-assets.py")
T=Path(tempfile.mkdtemp(prefix="brk"))
def store(name,files):
    root=T/name
    for p,b in files.items(): f=root/p; f.parent.mkdir(parents=True,exist_ok=True); f.write_bytes(b)
    return root
def held(d): return {str(p.relative_to(d)):p.read_bytes() for p in d.rglob("*") if p.is_file()}
def go(label,f):
    try: r=f(); print(f"{label}: went through, {r}")
    except BaseException as e: print(f"{label}: {type(e).__name__}: {str(e)[:150]}")
A="assets-out/a.glb"; B="assets-out/common/b.glb"; C="assets-out/common/c.glb"
one=store("s1",{A:b"a"*99}); two=store("s2",{B:b"b"*99,C:b"c"*99}); clash=store("s3",{A:b"other"*9,C:b"c"*99})
e1=pack.pack(one,[A],T/"r2.tgz"); e2=pack.pack(two,[B,C],T/"shared.tgz"); e3=pack.pack(clash,[A,C],T/"clash.tgz")
def r(e,f,d,l): return restore.restore(T/f,e["sha256"],d,l)
# 1 the same manifest name for both
d=T/"d1"; r(e1,"r2.tgz",d,"assets"); was=held(d)
go("both under one manifest name",lambda:r(e2,"shared.tgz",d,"assets")); print("  unchanged:",held(d)==was)
# 2 one file in both, differing
go("the second holds the first's file, changed",lambda:r(e3,"clash.tgz",d,"shared-models")); print("  unchanged:",held(d)==was)
# 3 a link failing after n files: what is left, does it mend on the next run
for n in range(3):
    d=T/f"d3{n}"; r(e1,"r2.tgz",d,"assets"); real=os.link; k=[0]
    def bad(a,b):
        k[0]+=1
        if k[0]>n: raise OSError(28,"No space left on device")
        real(a,b)
    with mock.patch.object(restore.os,"link",bad): go(f"disk full after {n} of 3 files",lambda:r(e2,"shared.tgz",d,"shared-models"))
    print("  left:",sorted(held(d))); go("  again",lambda:r(e2,"shared.tgz",d,"shared-models")); print("  whole:",len(held(d))==5)
# 4 killed in the middle of the publishing
d=T/"d4"
code=f'''
import importlib.util,os,signal
s=importlib.util.spec_from_file_location("r",{str(R/"scripts/cloud/restore.py")!r}); m=importlib.util.module_from_spec(s); s.loader.exec_module(m)
real=os.link
def die(a,b): real(a,b); os.kill(os.getpid(),signal.SIGKILL)
m.os.link=die
from pathlib import Path
m.restore(Path({str(T/"shared.tgz")!r}),{e2["sha256"]!r},{str(d)!r},"shared-models")
'''
p=subprocess.run([sys.executable,"-I","-c",code]); print("killed:",p.returncode,"left:",sorted(held(d)))
go("  again",lambda:r(e2,"shared.tgz",d,"shared-models")); print("  stage folders left behind:",len(list(d.glob(".vectorfs-restore-*"))))
# 5 an archive that carries a manifest of the other's as a file
def raw(name,files):
    recs=[{"path":p,"bytes":len(b),"sha256":hashlib.sha256(b).hexdigest()} for p,b in files.items()]
    with tarfile.open(T/name,"w:gz") as t:
        for p,b in [*files.items(),("FILE-MANIFEST.json",json.dumps(recs).encode())]:
            i=tarfile.TarInfo(p); i.size=len(b); t.addfile(i,io.BytesIO(b))
    return {"sha256":restore.sha256(T/name)}
d=T/"d5"; e=raw("m.tgz",{"manifests/shared-models.json":b"[]",A:b"a"*99})
go("an archive holding manifests/shared-models.json, restored as assets",lambda:r(e,"m.tgz",d,"assets")); print("  shared-models.json:",held(d).get("manifests/shared-models.json"))
go("  then the shared one",lambda:r(e2,"shared.tgz",d,"shared-models"))
d=T/"d6"; go("an archive holding its own manifest's name",lambda:r(e,"m.tgz",d,"shared-models")); print("  held:",sorted(held(d)))
# 6 labels
for l in ("../x","a/b",""):
    d=T/("l"+l.replace("/","_")); go(f"manifest name {l!r}",lambda:r(e1,"r2.tgz",d,l)); print("  held:",sorted(held(d)) if d.exists() else None, (T/"x.json").exists())
# 7 local builds of the two already there
d=T/"d7"; f=d/B; f.parent.mkdir(parents=True); f.write_bytes(b"built here"); r(e1,"r2.tgz",d,"assets")
go("a model built here in the way",lambda:r(e2,"shared.tgz",d,"shared-models")); print("  held:",sorted(held(d)))
# 8 pack: failing half way leaves the file and blocks the next try
real=pack.gzip.GzipFile.write
with mock.patch.object(pack.gzip.GzipFile,"write",side_effect=OSError(28,"full")): go("packing with the disk full",lambda:pack.pack(two,[B,C],T/"half.tgz"))
print("  left:",(T/"half.tgz").exists() and (T/"half.tgz").stat().st_size); go("  again",lambda:pack.pack(two,[B,C],T/"half.tgz"))
go("pack: a linked folder on the way",lambda:((T/"s2/assets-out/ln").symlink_to("/etc"),pack.pack(two,["assets-out/ln/hostname"],T/"ln.tgz"))[1]["files"])
go("pack: FILE-MANIFEST-like and odd names",lambda:pack.pack(store("s9",{"assets-out/a:b.glb":b"x"}),["assets-out/a:b.glb"],T/"colon.tgz")["files"])
go("  restoring it",lambda:restore.restore(T/"colon.tgz",restore.sha256(T/"colon.tgz"),T/"d9","shared-models"))
print("gz header",(T/"shared.tgz").read_bytes()[:12].hex())
shutil.rmtree(T)
