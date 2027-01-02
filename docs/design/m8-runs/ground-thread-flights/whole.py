"""The whole frame's 99%, and the frames that waited more than 2 ms in our parts together. usage: whole.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
from collections import Counter
def at(v,q): v=sorted(v); return v[min(len(v)-1,int(len(v)*q))] if v else float("nan")
def one(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fl=[f for f in r.all if f[1]>=rel]
    t=[f[2] for f in fl]; own=[sum(a for a,b in f[3].values()) for f in fl]; w=[(sum(b for a,b in f[3].values()),f) for f in fl]
    c=Counter(max(f[3].items(),key=lambda kv:kv[1][1])[0] for x,f in w if x>2)
    return n,at(t,.5),at(t,.99),at(own,.99),at(t,.999),max(t),sum(x>2 for x,_ in w),max(x for x,_ in w),sum(x for x,_ in w),len(fl),c.most_common(4)
with ProcessPoolExecutor(4) as e: G=list(e.map(one,sys.argv[2:]))
for g in G: print(f"{g[0]:14} middle {g[1]:6.2f}  99% {g[2]:6.2f} (own work {g[3]:6.2f})  99.9% {g[4]:6.2f}  longest {g[5]:6.1f} | waited > 2 ms: {g[6]:4} of {g[9]}, longest {g[7]:5.1f}, together {g[8]:6.0f} ms; "+", ".join(f"{k} {n}" for k,n in g[10]))
