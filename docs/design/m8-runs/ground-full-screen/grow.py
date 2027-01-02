import sys,glob; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
for p in sys.argv[1:]:
    r=read.Run(p); A=r.all
    for i,f in enumerate(A):
        if f[4].get("room made",0)>(1 if i==0 else 0) or "room made" in f[4] and f[4]["room made"]:
            print(p.split("/")[-1], f"frame {i} at {f[1]:.2f} s, phase {f[0]}")
            for k in range(max(0,i-3),min(len(A),i+4)):
                g=A[k]; T=lambda n: sum(g[3].get(n,(0,0))); tot=sum(sum(v) for n,v in g[3].items() if n.startswith("prepare terrain"))
                print(f"   {k-i:+d}: whole {g[2]:.2f} ms, prepare terrain {tot:.2f} (draw list {T('prepare terrain/draw list'):.2f}, building {T('prepare terrain/building'):.2f}, casters {T('prepare terrain/shadow casters'):.2f}), draws in all {g[4].get('draws in all',0):.0f}, room made {g[4].get('room made',0):.0f}")
