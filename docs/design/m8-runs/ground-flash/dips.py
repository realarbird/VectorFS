#!/usr/bin/env python3
"""The frames after the release where the ground falls back to coarse pieces. dips.py FILE..."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read
for p in sys.argv[1:]:
    r = read.Run(p); rel = next(t for _, t, *x, n, w in r.all if "release" in n)
    F = [(t - rel, c, n) for ph, t, tot, f, c, n, w in r.all if t > rel + 1]
    skip = [t for t, _, n in F if "view" in n] + [45.0]
    recent, dips, inner = [], [], []
    for (t, c, n), (t1, c1, _) in zip(F, F[1:]):
        if c.get("inner pieces let go", 0): inner.append((round(t, 2), int(c["inner pieces let go"])))
    for t, c, n in F:
        recent = [x for x in recent if x[0] > t - 1.0]
        a = c.get("nodes drawn", 0); m = sorted(x[1] for x in recent)[len(recent) // 2] if recent else a
        if a < 0.7 * m and not any(-0.1 < t - v < 3 for v in skip): dips.append((round(t, 2), int(a), int(c.get("nearest piece's zoom", 0))))
        recent.append((t, a))
    print(p.split("/")[-1], "frames", len(F), "coarse frames", len(dips), "frames letting inner pieces go", len(inner), "most kept", int(max(c.get("pieces kept", 0) for _, c, _ in F)), "over 4000 first at", next((round(t, 1) for t, c, _ in F if c.get("pieces let go", 0)), None))
    print("  coarse (time, pieces drawn, the nearest piece's zoom):", dips[:40])
    print("  let go (time, how many inner):", inner[:40])
