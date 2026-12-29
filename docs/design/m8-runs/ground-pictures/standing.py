import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
for path in sys.argv[1:]:
    r=read.Run(path); print(path.split("/")[-1]); S=[f for f in r.all if "standing" in f[0]]
    if not S: print({f[0] for f in r.all}); continue
    t0=S[0][1]; rows={}
    for f in S:
        k=int((f[1]-t0)//4)*4; c=f[4]
        a=rows.setdefault(k,[0]*7); a[0]+=1; a[1]+=c.get("nodes",0); a[2]+=c.get("pictures",0); a[3]+=c.get("pictures first asked for",0); a[4]=c.get("nodes drawn",0); a[5]=c.get("pieces in use",0); a[6]=c.get("pieces kept",0)
    print("  from s: frames, pieces built, pictures loaded, of them new, drawn, in use, kept")
    for k,a in sorted(rows.items()): print(f"  {k:3d}: "+", ".join(f"{v:.0f}" for v in a))
