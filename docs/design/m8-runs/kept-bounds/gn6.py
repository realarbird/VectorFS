"""GN6, GN2 and KB6 from gates6.sh gn6. usage: gn6.py small|big OLD NEW"""
import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read; from concurrent.futures import ProcessPoolExecutor
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mid=read.middle; mean=lambda v: sum(v)/len(v)
def get(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fr=[f for f in r.all if f[1]>=rel]; out={}
    part=lambda f,k: sum(f[3].get("prepare terrain/"+k,(0,0)))
    ter=lambda f: sum(sum(v) for k,v in f[3].items() if k.startswith("prepare terrain"))
    for p in ("standing","taking off"):
        P=[f for f in fr if f[0]==p]; row={"whole frame":mid([f[2] for f in P]),"the ground's part":mid([ter(f) for f in P]),"all the rest":mid([f[2]-ter(f) for f in P])}
        for k in ("choosing","shadow casters","letting go","stale","building","draw list","what's missing"): row[k]=mid([part(f,k) for f in P])
        out[p]=row
    go=sorted(part(f,"letting go") for f in fr); kept=[f[4].get("pieces kept",0) for f in fr]
    out["go"]=(mid([x for x in go if x>0.05] or go),go[-1],sum(x>2 for x in go),len(go),max(kept),mid(kept)); return n,out
if __name__=="__main__":
    k,o,n=sys.argv[1:4]; names=[f"gn6-{k}-{i}-{b}" for i in range(1,5) for b in (o,n)]
    with ProcessPoolExecutor(4) as e: G=dict(e.map(get,names))
    for p in ("standing","taking off"):
        for row in G[names[0]][p]:
            a=[G[f"gn6-{k}-{i}-{o}"][p][row] for i in range(1,5)]; b=[G[f"gn6-{k}-{i}-{n}"][p][row] for i in range(1,5)]; d=[y-x for x,y in zip(a,b)]; m=mean(d); se=(sum((x-m)**2 for x in d)/3/4)**.5
            print(f"{k} {o}->{n}, {p:10}, {row:18}: {mean(a):6.2f} -> {mean(b):6.2f}  {m:+.2f} ± {se:.2f} ({100*m/max(mean(a),1e-9):+.1f}%)  {' '.join(f'{x:+.2f}' for x in d)}")
    for x in names: print(x,"letting go: middle of those over 0.05 ms %.2f, worst %.2f, over 2 ms %d of %d frames; most kept %d, middle %d"%G[x]["go"])
