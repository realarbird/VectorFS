import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"
def one(p):
    r=read.Run(F+p+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fr=[f for f in r.all if f[1]>=rel]
    out={}
    for ph in dict.fromkeys(f[0] for f in fr):
        v=[f for f in fr if f[0]==ph]; ms=lambda f:sum(sum(x) for n,x in f[3].items() if n.startswith("prepare terrain")); dl=lambda f:sum(f[3].get("prepare terrain/draw list",(0,0)))
        out[ph]=(read.middle([f[2] for f in v]),read.middle([ms(f) for f in v]),read.middle([dl(f) for f in v]),len(v))
    v=fr; out["all"]=(read.middle([f[2] for f in v]),read.middle([sum(sum(x) for n,x in f[3].items() if n.startswith("prepare terrain")) for f in v]),read.middle([sum(f[3].get("prepare terrain/draw list",(0,0))) for f in v]),len(v))
    return out
for kind in sys.argv[1:]:
    runs={}
    for i,b in enumerate("23322332",1): runs.setdefault(b,[]).append(one(f"fs-{kind}-{i}-{b}"))
    print(kind)
    for ph in runs["2"][0]:
        a=[r[ph] for r in runs["2"]]; b=[r[ph] for r in runs["3"]]
        m=lambda x,k: sum(v[k] for v in x)/len(x)
        print(f"  {ph:14} whole frame, old: "+" ".join(f"{v[0]:.2f}" for v in a)+" | new: "+" ".join(f"{v[0]:.2f}" for v in b)+f" | {m(b,0)-m(a,0):+.2f} ms ({100*(m(b,0)/m(a,0)-1):+.1f}%); ground {m(a,1):.2f} -> {m(b,1):.2f}; draw list {m(a,2):.2f} -> {m(b,2):.2f}; frames {m(a,3):.0f}/{m(b,3):.0f}")
