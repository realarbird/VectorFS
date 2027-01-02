"""What putting a finished piece in costs, and the frames over 2 ms. usage: putin.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
def at(v,q): v=sorted(v); return v[min(len(v)-1,int(len(v)*q))] if v else float("nan")
P=("put in, making buffers, ms","put in, writing, ms","put in, the list, ms","put in, dropping the old, ms")
def one(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fl=[f for f in r.all if f[1]>=rel]; out=[f"== {n}"]
    rows=[]
    for f in fl:
        b=sum(f[3].get("prepare terrain/building",(0,0))); p=sum(f[3].get("prepare terrain/putting in",(0,0))); rows.append((b+p,b,p,f))
    N=sum(f[4].get("nodes",0) for f in fl); tot=sum(x[2] for x in rows); parts=[sum(f[4].get(k,0) for f in fl) for k in P]
    out.append(f"  pieces {N:.0f}, old dropped {sum(f[4].get('old pieces dropped',0) for f in fl):.0f}; us a piece: {tot/N*1e3:.1f} the whole part; "+"; ".join(f"{k[8:-4]} {x/N*1e3:.1f}" for k,x in zip(P,parts)))
    full=[x for x in rows if x[3][4].get("nodes",0)>=32]; out.append(f"  frames with 32 or more: {len(full)}; their part middle {at([x[0] for x in full],.5):.2f} ms, 99% {at([x[0] for x in full],.99):.2f}; frames with any: {sum(x[3][4].get('nodes',0)>0 for x in rows)} of {len(rows)}; over 0.5: {sum(x[0]>.5 for x in rows)}, over 2: {sum(x[0]>2 for x in rows)}")
    for lo,hi in ((1,4),(5,8),(9,16),(17,31),(32,99)):
        v=[x for x in rows if lo<=x[3][4].get("nodes",0)<=hi]
        if v: out.append(f"    {lo:2}-{hi:2} pieces: {len(v):5} frames, part middle {at([x[0] for x in v],.5):.3f}, 99% {at([x[0] for x in v],.99):.2f}, worst {max(x[0] for x in v):.2f}; us a piece, middle {at([x[0]/x[3][4]['nodes']*1e3 for x in v],.5):.0f}")
    for x in sorted(rows,key=lambda x:-x[0])[:12]:
        f=x[3]; c=f[4]; out.append(f"    {x[0]:6.2f} ms (building {x[1]:.2f}, putting in {x[2]:.2f}) frame {f[2]:6.1f} ms, {f[1]-rel:6.1f} s, {f[0]}; pieces {c.get('nodes',0):.0f}, old {c.get('old pieces dropped',0):.0f}; "+", ".join(f"{k[8:-4]} {c.get(k,0):.2f}" for k in P))
    return "\n".join(out)
if __name__=="__main__":
    with ProcessPoolExecutor(4) as e:
        for t in e.map(one,sys.argv[2:]): print(t)
