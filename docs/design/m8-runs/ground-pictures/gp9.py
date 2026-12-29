"""GP9 over the same seconds of both flights: from the first picture that arrives in either to the last (the lead, 29 December, 04:33 UTC). usage: gp9.py KIND OLD NEW"""
import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; k,a,b=sys.argv[1:4]
def get(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5])
    return [(f[1]-rel,f[2],f[4].get("pictures",0)) for f in r.all if f[1]>=rel]
D=[[],[]]; W=[[],[]]
for i in range(1,5):
    x,y=get(f"gp7c-{k}-{i}-{a}"),get(f"gp7c-{k}-{i}-{b}"); t=[f[0] for f in x+y if f[2]>0]; lo,hi=min(t),max(t); row=[]
    for j,v in enumerate((x,y)):
        g=sorted(f[1] for f in v if lo<=f[0]<=hi); row+=[len(g),sum(g)/len(g),g[len(g)//2],g[int(.95*len(g))],g[-1]]
    D[0].append(row[6]-row[1]); D[1].append(row[8]-row[3]); print(f"{k} round {i}, {lo:.1f} to {hi:.1f} s: frames {row[0]}/{row[5]}, mean {row[1]:.2f} -> {row[6]:.2f}, middle {row[2]:.1f} -> {row[7]:.1f}, 95% {row[3]:.1f} -> {row[8]:.1f}, worst {row[4]:.1f} -> {row[9]:.1f}")
for n,d in zip(("mean","95%"),D):
    m=sum(d)/4; print(f"   {n}: longer by {m:+.2f} ± {(sum((v-m)**2 for v in d)/12)**.5:.2f} ms")
