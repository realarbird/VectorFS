import subprocess,sys,re
R=sys.argv[1]
def run(kind):
    if kind=="py": c=[sys.executable,"-m","unittest","scripts.cloud.tests.test_restore_and_env.PackTests","scripts.cloud.tests.test_restore_and_env.RestoreTests"]; c=[sys.executable,R+"/scripts/cloud/tests/test_restore_and_env.py","PackTests","RestoreTests"]
    else: c=["cargo","test","--release","--locked","-p","xtask","package::"]
    p=subprocess.run(c,cwd=R,capture_output=True,text=True); t=p.stdout+p.stderr
    bad=sorted(set(re.findall(r"^(?:FAIL|ERROR): (\w+)",t,re.M)+re.findall(r"^test (\S+) \.\.\. FAILED",t,re.M)))
    return p.returncode,bad,(t[-600:] if p.returncode and not bad else "")
P=[("py","as it is",None,None,None),
("py","the file's time in the tar","scripts/cloud/pack-assets.py","member.size, member.mode = len(body), 0o644","member.size, member.mode, member.mtime = len(body), 0o644, int((Path(storage) / name).stat().st_mtime) if name != 'FILE-MANIFEST.json' else 0"),
("py","the clock in the gzip","scripts/cloud/pack-assets.py",", mtime=0)",")"),
("py","the order as given","scripts/cloud/pack-assets.py","names = sorted(names)","names = list(names)"),
("py","both manifests under the kind","scripts/cloud/restore.py",'entry.get("manifest", entry["kind"])','entry["kind"]'),
("py","no preflight of changed files","scripts/cloud/restore.py","if target.exists() and (not target.is_file()","if False and (not target.is_file()"),
("rs","as it is",None,None,None),
("rs","one model left out of the list","xtask/src/package.rs",'    "airports/common/kit/common_windsock.glb",\n    "terrain','    "terrain'),  # and 12 to 11
("rs","the first manifest only","xtask/src/package.rs",'for name in MANIFESTS {','for name in &MANIFESTS[..1] {'),
("rs","a missing manifest passed over","xtask/src/package.rs",'''        let manifest = fs::read_to_string(&path)
            .map_err(|e| format!("can't read {}: {e}. {restore}", path.display()))?;
        records.extend(''','''        let Ok(manifest) = fs::read_to_string(&path) else { continue };
        records.extend('''),
("rs","the hash not compared","xtask/src/package.rs",'if record["sha256"] != sha256(&bytes).as_str() || record["bytes"]','if record["bytes"]'),
]
for kind,name,f,a,b in P:
    if f:
        s=open(R+"/"+f).read(); assert s.count(a)==1,(name,s.count(a)); open(R+"/"+f,"w").write(s.replace(a,b))
    try: print(kind,"|",name,"|",*run(kind),flush=True)
    finally:
        if f: open(R+"/"+f,"w").write(s)
