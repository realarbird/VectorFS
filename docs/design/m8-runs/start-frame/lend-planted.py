import subprocess,sys,os,re
W="/home/user/VectorFS/.cache/runtime/wt-lend"; S="/tmp/claude-0/s/624733534552/scratchpad"
env=dict(os.environ,CARGO_TARGET_DIR="/home/user/VectorFS/.cache/runtime/target/claude2-lend",CARGO_PROFILE_DEV_DEBUG="0",CARGO_INCREMENTAL="0")
K="crates/vfs-app/src/kit.rs"; P="crates/vfs-model/src/pass.rs"; M="crates/vfs-app/src/main.rs"
plants=[
("as it is",None,None,None),
("the lent setup ignored",K,"let mut setup = lent.filter(|lent| lent.fits(gpu, view_layout)).cloned();","let mut setup: Option<ModelSetup> = lent.filter(|_| false).cloned();"),
("the check left out",K,"lent.filter(|lent| lent.fits(gpu, view_layout)).cloned()","lent.cloned()"),
("the layout alone checked",P,"self.made_for == MadeFor::new(gpu, view_layout)","self.made_for.view_layout == MadeFor::new(gpu, view_layout).view_layout"),
("the instance alone checked",P,"self.made_for == MadeFor::new(gpu, view_layout)","self.made_for.instance == MadeFor::new(gpu, view_layout).instance"),
("no kit without a setup",K,"None => AircraftModelPass::try_from_asset(gpu, view_layout, asset)?,","None => { let _ = view_layout; return Err(GlbAsset::from_slice(&[]).unwrap_err()) }"),
("a set for each model",K,"setup.get_or_insert_with(|| pass.setup());",""),
("the window lends nothing",M,"kit::WindowKit::beside(&mut renderer, &aircraft)","kit::WindowKit::new(&mut renderer)"),
("glass drawn with the plain pipeline",P,"            pipelines: self.pipelines.clone(),\n","            pipelines: { let mut p = self.pipelines.clone(); p.swap_glass(); p },\n"),
]
for name,f,a,b in plants:
    if "glass drawn" in name: continue
    if f:
        s=open(f"{W}/{f}").read(); assert s.count(a)==1,(name,s.count(a)); open(f"{W}/{f}","w").write(s.replace(a,b))
    try:
        if name.startswith("the window"):
            r=subprocess.run(["timeout","900","cargo","check","--release","--locked","-p","vfs-app"],cwd=W,env=env,capture_output=True,text=True,stdin=subprocess.DEVNULL)
            print(name,"| the plain build",r.returncode,re.findall(r"^error.*",r.stderr,re.M)[:2],flush=True)
        r=subprocess.run(["timeout","900","cargo","test","--release","--locked","-p","vfs-app","--","kit::"],cwd=W,env=env,capture_output=True,text=True,stdin=subprocess.DEVNULL)
        o=r.stdout+r.stderr
        print(name,"|",r.returncode,re.findall(r"test result.*?failed",o),re.findall(r"^test (\S+) \.\.\. FAILED",o,re.M),re.findall(r"^error.*",o,re.M)[:2],flush=True)
    finally:
        if f: subprocess.run(["git","checkout","-q","--",f],cwd=W,check=True)
