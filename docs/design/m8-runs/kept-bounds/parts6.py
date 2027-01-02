import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mid=read.middle; mean=lambda v: sum(v)/len(v)
k,o,n,ph=sys.argv[1:5]
def get(x):
    r=read.Run(F+x+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fr=[f for f in r.all if f[1]>=rel and f[0]==ph]
    return {k:mid([sum(f[3].get(k,(0,0))) for f in fr]) for k in {k for f in fr for k in f[3]}}
R=[(get(f"gn6-{k}-{i}-{o}"),get(f"gn6-{k}-{i}-{n}")) for i in range(1,5)]
for q in sorted({q for a,b in R for q in (*a,*b) if not q.startswith("prepare terrain")}):
    d=[b.get(q,0)-a.get(q,0) for a,b in R]; m=mean(d)
    if abs(m)>0.06: print(f"{k} {ph} {q:36} {mean([a.get(q,0) for a,_ in R]):6.2f} {m:+.2f}  ({' '.join(f'{x:+.2f}' for x in d)})")
