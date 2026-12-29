import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mean=lambda v: sum(v)/len(v) if v else 0
k,a,b=sys.argv[1:4]; w=int(sys.argv[4]) if len(sys.argv)>4 else 5
def get(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); B={}
    for f in r.all:
        t=f[1]-rel
        if 0<=t<100:
            g={x[16:]:sum(v) for x,v in f[3].items() if x.startswith("prepare terrain/")}
            B.setdefault(int(t//w*w),[]).append((f[2],sum(g.values()),g,f[4].get("draws in all",0),f[4].get("nodes",0),f[4].get("pieces kept",0)))
    return B
A=[get(f"gp7c-{k}-{i}-{a}") for i in range(1,5)]; C=[get(f"gp7c-{k}-{i}-{b}") for i in range(1,5)]
for t in sorted(A[0]):
    x=[f for r in A for f in r.get(t,[])]; y=[f for r in C for f in r.get(t,[])]
    names={n for f in x+y for n in f[2]}; d=sorted(((mean([f[2].get(n,0) for f in y])-mean([f[2].get(n,0) for f in x]),n) for n in names),key=lambda p:-abs(p[0]))[:4]
    print(f"{t:3}: frames {len(x)}/{len(y)}, whole {mean([f[0] for f in x]):.1f} -> {mean([f[0] for f in y]):.1f}, ground {mean([f[1] for f in x]):.1f} -> {mean([f[1] for f in y]):.1f}, draws {mean([f[3] for f in x]):.0f}/{mean([f[3] for f in y]):.0f}, built {sum(f[4] for f in x):.0f}/{sum(f[4] for f in y):.0f}, kept {mean([f[5] for f in x]):.0f}/{mean([f[5] for f in y]):.0f};",", ".join(f"{n} {v:+.2f}" for v,n in d))
