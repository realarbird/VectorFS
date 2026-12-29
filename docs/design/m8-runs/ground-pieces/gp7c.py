"""The timed series: four rounds of each size, one build after the other. usage: gp7.py KIND OLD NEW"""
import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mid=read.middle; mean=lambda v: sum(v)/len(v); memo={}
def get(n):
    if n in memo: return memo[n]
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); P={}
    for f in r.all:
        if f[1]>=rel: P.setdefault(f[0],[]).append(f)
    ter=lambda f: sum(sum(v) for k,v in f[3].items() if k.startswith("prepare terrain")); q=lambda v,x: sorted(v)[min(len(v)-1,int(len(v)*x))]
    pic=[f for f in r.all if f[1]>=rel and f[4].get("pictures",0)>0]
    memo[n]=({p:(mid([f[2] for f in P[p]]),mid([ter(f) for f in P[p]]),mid([f[2]-ter(f) for f in P[p]])) for p in P},
      (len(pic),q([f[2] for f in pic],.5),q([f[2] for f in pic],.95),max(f[2] for f in pic),mid([sum(f[3].get("prepare terrain/pictures",(0,0))) for f in pic]),q([sum(f[3].get("prepare terrain/pictures",(0,0))) for f in pic],.95))); return memo[n]
def show(kind,old,new,runs):
    R=[(get(a),get(b)) for a,b in runs]
    for p in ("standing","taking off"):
        for i,name in enumerate(("whole frame","the ground's part","all the rest")):
            d=[b[0][p][i]-a[0][p][i] for a,b in R]; m=mean(d); se=(sum((x-m)**2 for x in d)/(len(d)-1)/len(d))**.5; base=mean([a[0][p][i] for a,_ in R])
            print(f"{kind}, {old} to {new}, {p}, {name}: {base:.2f} -> {mean([b[0][p][i] for _,b in R]):.2f}, {m:+.2f} ± {se:.2f} ms ({100*m/base:+.1f}%) ({' '.join(f'{x:+.2f}' for x in d)})")
    for j,b in ((0,old),(1,new)): print(f"   {b}: frames in which pictures arrive: "+"; ".join(f"{x[j][1][0]}, middle {x[j][1][1]:.1f}, 95% {x[j][1][2]:.1f}, worst {x[j][1][3]:.1f}, pictures' part {x[j][1][4]:.2f}/{x[j][1][5]:.2f}" for x in R))
if __name__=="__main__":
    k,o,n=sys.argv[1:4]; show(k,o,n,[(f"gp7c-{k}-{i}-{o}",f"gp7c-{k}-{i}-{n}") for i in range(1,5)])
    if (k,o,n)==("small","2k","3k"): show("small, both sets",o,n,[(f"fs-small-{a}-2",f"fs-small-{b}-3") for a,b in ((1,2),(4,3),(5,6),(8,7))]+[(f"gp7c-{k}-{i}-{o}",f"gp7c-{k}-{i}-{n}") for i in range(1,5)])
