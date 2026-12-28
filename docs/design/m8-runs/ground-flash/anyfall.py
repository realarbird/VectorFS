#!/usr/bin/env python3
"""Frames from the release with any fall of the camera's, by part of the path, and the size of the largest piece that fell. usage: anyfall.py FILE..."""
import sys, read
from collections import Counter
for p in sys.argv[1:]:
    r=read.Run(p); at=next(f[1] for f in r.all if "release;" in f[5]); F=[f for f in r.all if f[1]>=at]; c,n,z=Counter(),Counter(),Counter()
    for f in F:
        k=f[4]; n[f[0]]+=1
        if sum(k.get("camera fell, "+w,0) for w in ("let go","let go earlier","never built")): c[f[0]]+=1; z[int(k.get("largest fell, zoom",0))]+=1
    print(f"{p.split('/')[-1][:-7]}: {sum(c.values())} of {len(F)} frames ({100*sum(c.values())/len(F):.1f}%); "+", ".join(f"{q} {c[q]} of {n[q]}" for q in n)+"; largest piece's zoom: "+", ".join(f"{a}: {b}" for a,b in sorted(z.items())))
