"""KB6: the two choosings, and every part longer by over 0.05 ms, by phase. 7k without the kept bounds, 8k with."""
import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mid=read.middle; mean=lambda v: sum(v)/len(v)
def get(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); P={}
    for f in r.all:
        if f[1]>=rel: P.setdefault(f[0],[]).append(f)
    names={k for f in r.all for k in f[3]}; two=lambda f: sum(sum(f[3].get("prepare terrain/"+k,(0,0))) for k in ("choosing","shadow casters"))
    return {p:(len(v),mid([f[2] for f in v]),mid([two(f) for f in v]),{k:(mid([sum(f[3].get(k,(0,0))) for f in v]),mean([sum(f[3].get(k,(0,0))) for f in v])) for k in names}) for p,v in P.items()}
A=[get(f"kb6-{i}-7k") for i in (1,2)]; B=[get(f"kb6-{i}-8k") for i in (1,2)]
for p in A[0]:
    if any(p not in x for x in A+B): continue
    a,b=mean([x[p][2] for x in A]),mean([x[p][2] for x in B]); w,v=mean([x[p][1] for x in A]),mean([x[p][1] for x in B])
    print(f"{p:14} the two choosings {a:5.2f} -> {b:5.2f} ({b-a:+.2f}); whole frame {w:5.2f} -> {v:5.2f}; pairs {' '.join(f'{y[p][2]-x[p][2]:+.2f}' for x,y in zip(A,B))}; frames {[x[p][0] for x in A+B]}")
    for k in sorted({k for x in A+B for k in x[p][3]}):
        d=[mean([x[p][3].get(k,(0,0))[j] for x in B])-mean([x[p][3].get(k,(0,0))[j] for x in A]) for j in (0,1)]
        if d[0]>0.05 or d[1]>0.1: print(f"      longer: {k:40} middle {d[0]:+.2f}, mean {d[1]:+.2f}  (mean before {mean([x[p][3].get(k,(0,0))[1] for x in A]):.2f})")
