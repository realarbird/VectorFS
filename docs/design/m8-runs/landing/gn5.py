"""GN5's flights: pieces built and let go, in flights of the build without limit 2 (5k) and with it. usage: gn5.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
def get(n):
    r=read.Run(F+n+".tsv.gz"); fr=[f for f in r.all if f[0]!="before"]; o={}
    for p in ("loading","standing","taking off","to the city","over the city"):
        ff=[f for f in fr if f[0]==p]
        if ff:
            b=sum(f[4].get("nodes",0) for f in ff); k=[f[4].get("pieces kept",0) for f in ff]; o[p]=(b,k[0],k[-1])
    b=sum(v[0] for v in o.values()); first=next(f[4].get("pieces kept",0) for f in fr); last=fr[-1][4].get("pieces kept",0)
    return f"{n:18} built {b:5.0f}, kept {first:.0f} to {last:.0f}, let go about {b-(last-first):5.0f} | "+"; ".join(f"{p} {v[0]:.0f}" for p,v in o.items())
if __name__=="__main__":
    with ProcessPoolExecutor(4) as e:
        for l in e.map(get,sys.argv[2:]): print(l)
