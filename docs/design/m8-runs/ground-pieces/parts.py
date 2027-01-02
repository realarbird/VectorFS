import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mean=lambda v: sum(v)/len(v)
def get(n,ph):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fr=[f for f in r.all if f[1]>=rel and f[0]==ph]
    names={k for f in fr for k in f[3] if k.startswith("prepare terrain")}
    return {k:read.middle([sum(f[3].get(k,(0,0))) for f in fr]) for k in names}, {k:mean([f[4].get(k,0) for f in fr]) for k in ("draws in all","nodes drawn","pieces in use","nodes","pictures")}
sets={"fs":[("fs-small-%d-2"%a,"fs-small-%d-3"%b) for a,b in ((1,2),(4,3),(5,6),(8,7))],"gp":[(f"gp7-small-{i}-2k",f"gp7-small-{i}-3k") for i in range(1,5)],"p1":[(f"gp7-small-{i}-3k",f"gp7-small-{i}-4k") for i in range(1,5)]}
for k in ("small","big"):
    for a,b in (("4k","5k"),("5k","6k")): sets[f"c-{k}-{a}"]=[(f"gp7c-{k}-{i}-{a}",f"gp7c-{k}-{i}-{b}") for i in range(1,5)]
for s in sys.argv[1:]:
    for ph in ("standing","taking off"):
        R=[(get(a,ph),get(b,ph)) for a,b in sets[s]]; print(s,ph)
        for k in sorted({k for a,b in R for k in (*a[0],*b[0])}):
            d=[b[0].get(k,0)-a[0].get(k,0) for a,b in R]; m=mean(d)
            if abs(m)>0.01: print(f"   {k:34} {mean([a[0].get(k,0) for a,_ in R]):.2f} {m:+.3f}  ({' '.join(f'{x:+.2f}' for x in d)})")
        print("   counts:", {k:(round(mean([a[1][k] for a,_ in R]),1),round(mean([b[1][k] for _,b in R]),1)) for k in R[0][0][1]})
