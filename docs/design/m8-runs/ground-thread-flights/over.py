"""For OG17: how far frames stick out of the ordinary frame round them (read.py's: the middle within 5 s), flight by flight. usage: over.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
def at(v,q): v=sorted(v); return v[min(len(v)-1,int(len(v)*q))]
def one(n):
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); L=[]; ours=[]
    for i,f in enumerate(r.all):
        if f[1]<rel: continue
        u=r.ordinary(i)[0]; L.append((f[2],f[2]-u,f[2]/u))
    return n,at([x[0] for x in L],.99),at([x[1] for x in L],.99),at([x[2] for x in L],.99),sum(x[1]>8 for x in L),sum(x[1] for x in L if x[1]>8)
with ProcessPoolExecutor(4) as e: G=list(e.map(one,sys.argv[2:]))
K=("99%, ms","99% over the ordinary, ms","99% as a share of the ordinary","frames over by 8 ms","their ms")
import statistics as st
by={}
for g in G: by.setdefault(g[0][:-4]+g[0][-2:],[]).append(g[1:])
for p in dict.fromkeys(k[:-2] for k in by):
    for j,k in enumerate(K):
        f=[x[j] for x in by[p+"-f"]]; t=[x[j] for x in by[p+"-t"]]; sd=((st.variance(f)+st.variance(t))/2)**.5
        print(f"{p:8} {k:32} frame {st.mean(f):8.2f} ({' '.join(f'{x:.2f}' for x in f)}) | thread {st.mean(t):8.2f} ({' '.join(f'{x:.2f}' for x in t)}) | {st.mean(t)-st.mean(f):+.2f}; spread {sd:.2f}, of the difference of two means {sd*(2/3)**.5:.2f}")
