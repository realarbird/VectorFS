#!/usr/bin/env python3
"""Check FM4: fm4.py FOLDER. Hitches of the warm flights after the release with a frame over 12 ms over the
ordinary one, by the finest part: the same part within 2 s in how many of the three runs."""
import glob, os, sys
from collections import defaultdict
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read
STEADY = {"prepare terrain/shadow casters", "recording/finish", "prepare terrain/choosing", "recording/geometry", "recording/shadows", "prepare terrain/draw list", "prepare cockpit/rest"}
tot = defaultdict(lambda: [0, 0, 0])
for icao in ("EHAM", "KJAC", "KJFK", "KLGA", "N07"):
    seen = []
    for p in sorted(glob.glob(f"{sys.argv[1]}/{icao}-warm*.gz")):
        run = read.Run(p); rel = next(t for _, t, *_x, notes, _w in run.all if "release" in notes)
        hs = []; last = {}
        for i, (phase, t, total, fine, *_r) in enumerate(run.all):
            if phase in ("before", "loading"): continue
            usual, parts = run.ordinary(i)
            if total - usual <= 12: continue
            over = sorted(((sum(v) - parts.get(x, 0.0), x) for x, v in fine.items()), reverse=True)
            name = "everything slower at once" if sum(o for o, x in over if x in STEADY) > 0.5 * (total - usual) else over[0][1]
            if t - last.get(name, -9) >= 0.5: hs.append((name, t - rel))
            last[name] = t
        seen.append(hs)
    for r, hs in enumerate(seen):
        for name, t in hs:
            k = 1 + sum(any(n == name and abs(u - t) <= 2 for n, u in o) for q, o in enumerate(seen) if q != r)
            tot[name][k - 1] += 1
print("part: hitches seen in one run only, in two, in all three")
for name, k in sorted(tot.items(), key=lambda kv: -sum(kv[1])): print(f"{name}: {k[0]} {k[1]} {k[2]}")
