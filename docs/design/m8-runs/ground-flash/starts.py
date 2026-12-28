#!/usr/bin/env python3
"""How long a start takes (docs/design/m8-ground-flash-mend.md, RC1): from the launch, seconds until the ground is ready as the app tells it, the release,
and the ground at rest: the first second in which no piece is built. usage: starts.py FILE..."""
import sys, read
for p in sys.argv[1:]:
    r=read.Run(p); at=lambda s: next((f[1] for f in r.all if s in f[5]),None); go,gnd,rel=at("launch "),at("the ground is ready"),at("release;")
    G=[f for f in r.all if f[1]>=go]; last=rest=None
    for f in G:
        if f[4].get("nodes",0): last=f[1]
        elif last and f[1]-last>1.0: rest=last; break
    a=[f for f in G if f[1]<=(rest or 1e9)]; s=lambda n: int(sum(f[4].get(n,0) for f in a))
    print(f"{p.split('/')[-1].replace('.tsv.gz','')}: ready {'-' if gnd is None else f'{gnd-go:.2f}'}, released {rel-go:.2f}, at rest {'-' if rest is None else f'{rest-go:.2f}'}; until then {s('nodes')} pieces, {s('heights first asked for')} heights, {s('pictures first asked for')} pictures, middle frame {read.middle([f[2] for f in a]):.1f} ms")
