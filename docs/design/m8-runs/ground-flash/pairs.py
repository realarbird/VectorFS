import read
mid=read.middle; mean=lambda v: sum(v)/len(v)
def get(n):
    P={}
    for f in read.Run(n+".tsv.gz").all: P.setdefault(f[0],[]).append(f)
    ter=lambda f: sum(sum(v) for k,v in f[3].items() if k.startswith("prepare terrain"))
    return {p:(mid([f[2] for f in P[p]]),mid([ter(f) for f in P[p]]),mid([f[2]-ter(f) for f in P[p]])) for p in ("standing","taking off")}
R=[(get(f"pair-{a}-1"),get(f"pair-{b}-2")) for a,b in ((1,2),(4,3),(5,6),(8,7))]
for p in ("standing","taking off"):
    for i,name in enumerate(("whole frame","the ground's part","all the rest")):
        d=[b[p][i]-a[p][i] for a,b in R]; m=mean(d); se=(sum((x-m)**2 for x in d)/3/4)**.5
        print(f"{p}, {name}: {mean([a[p][i] for a,_ in R]):.2f} -> {mean([b[p][i] for _,b in R]):.2f}, difference {m:+.2f} ± {se:.2f} ({' '.join(f'{x:+.2f}' for x in d)})")
