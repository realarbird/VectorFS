#!/usr/bin/env python3
"""What the counting builds wrote (docs/design/m8-ground-flash-mend.md): falls, pieces, requests, times. usage: count.py FILE..."""
import os, sys
sys.path.insert(0, os.environ.get("READ", os.path.dirname(os.path.abspath(__file__))))
import read
for path in sys.argv[1:]:
    r = read.Run(path)
    at = lambda s: next((f[1] for f in r.all if s in f[5]), None)
    rel, gnd, go = at("release;"), at("the ground is ready"), at("launch ")
    F = [f for f in r.all if f[1] >= rel]
    print(f"{path.split('/')[-1]}: {len(F)} frames from the release; ground ready {gnd - go if gnd and go is not None else -1:.2f} s, released {rel - go:.2f} s after the launch")
    falls = {}
    for w in ("camera", "shadows"):
        for x in ("let go", "let go earlier", "never built", "stale"):
            falls[f"{w}, {x}"] = [f[1] - rel for f in F if f[4].get(f"{w} fell, {x}", 0)]
    print("  falls:", "; ".join(f"{k} {len(v)}" + (f" (first {v[0]:.0f} s)" if v else "") for k, v in falls.items() if k != "camera, stale"))
    c = lambda n: [f[4].get(n, 0) for f in F]
    whole = lambda n: sum(f[4].get(n, 0) for f in r.all if go is not None and f[1] >= go)
    print(f"  in use at most {max(c('pieces in use')):.0f}, kept at most {max(c('pieces kept')):.0f}, built {whole('nodes'):.0f}; asked for {whole('heights first asked for'):.0f} heights, {whole('pictures first asked for'):.0f} pictures")
    ms = lambda f, n: sum(f[3].get(n, (0, 0)))
    let = sorted(ms(f, "prepare terrain/letting go") for f in F)
    phases = {}
    for f in F: phases.setdefault(f[0], []).append(f)
    print(f"  letting go: middle {let[len(let)//2]:.3f} ms, 99th {let[len(let)*99//100]:.3f}, worst {let[-1]:.2f}")
    print("  middle frame, ms (choosing, casters):", "; ".join(f"{p} {read.middle([f[2] for f in v]):.2f} ({read.middle([ms(f, 'prepare terrain/choosing') for f in v]):.2f}, {read.middle([ms(f, 'prepare terrain/shadow casters') for f in v]):.2f})" for p, v in phases.items()))
