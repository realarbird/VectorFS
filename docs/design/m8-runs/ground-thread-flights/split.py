"""The ground building's part, split into the thread's own work and its waiting. usage: split.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
def at(v,q): v=sorted(v); return v[min(len(v)-1,int(len(v)*q))] if v else float("nan")
K=("prepare terrain/building","prepare terrain/putting in")
def one(n):
    fr=list(read.frames(F+n+".tsv.gz")); rel=next(f[1] for f in fr if "release;" in f[4]); fl=[f for f in fr if f[1]>=rel]; rows=[]
    for ph,t,p,c,notes in fl:
        v=[p.get(k,(0.,0.,0,0)) for k in K]; own=sum(x[1] for x in v); wait=sum(max(0,x[0]-x[1]) if x[2] else 0 for x in v); push=sum(max(0,x[0]-x[1]) if not x[2] else 0 for x in v)
        rows.append((own+wait,own,wait,push,ph,t,c,v))
    out=[f"== {n}: own 99% {at([r[1] for r in rows],.99):.2f}, worst {max(r[1] for r in rows):.2f}, over 2 ms {sum(r[1]>2 for r in rows)}; waiting: frames with any {sum(r[2]>.02 for r in rows)}, together {sum(r[2] for r in rows):.0f} ms, worst {max(r[2] for r in rows):.2f}, over 1 ms {sum(r[2]>1 for r in rows)}"]
    o=sum(r[1] for r in rows); N=sum(r[6].get("nodes",0) for r in rows); idle=at([r[1] for r in rows if not r[6].get("nodes",0)],.5)
    out.append(f"   own us a piece over an idle frame's {idle*1e3:.0f} us: {(o-idle*len(rows))/max(N,1)*1e3:.1f}; waiting in all over pieces {sum(r[2] for r in rows)/max(N,1)*1e3:.1f}")
    for r in sorted(rows,reverse=True,key=lambda r:r[0])[:7]:
        out.append(f"   {r[0]:6.2f} = own {r[1]:.2f} + waiting {r[2]:.2f} (pushed aside {r[3]:.2f}) at {r[5]-rel:.1f} s {r[4]}; pieces {r[6].get('nodes',0):.0f}; building w/c/gave/pushed {r[7][0]}, putting in {r[7][1]}")
    return "\n".join(out)
with ProcessPoolExecutor(4) as e:
    for t in e.map(one,sys.argv[2:]): print(t)
