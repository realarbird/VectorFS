#!/usr/bin/env python3
"""Each hitch by the finest part that is most over its ordinary time (docs/design/m8-first-minutes.md):
fine.py FOLDER. Then every frame more than 16 ms over, after the release and before it."""
import glob, os, sys
from collections import defaultdict
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read
low = lambda v: sorted(v)[len(v)//2] if len(v) % 2 else sum(sorted(v)[len(v)//2-1:len(v)//2+1]) / 2
runs = defaultdict(list)
for p in sorted(glob.glob(sys.argv[1] + "/*-*[0-9].tsv.gz")):
    icao, kind = os.path.basename(p).split(".")[0].split("-")
    runs[icao, kind[:-1]].append((p, read.Run(p)))
icaos = list(dict.fromkeys(k[0] for k in runs))
STEADY = {"prepare terrain/shadow casters", "recording/finish", "prepare terrain/choosing", "recording/geometry", "recording/shadows", "prepare terrain/draw list", "prepare cockpit/rest"}
big = []
for kind in ("cold", "warm"):
    cost, n, worst = defaultdict(lambda: defaultdict(list)), defaultdict(lambda: defaultdict(list)), defaultdict(float)
    for icao in icaos:
        for path, run in runs[icao, kind]:
            c, k = defaultdict(float), defaultdict(int)
            last = {}
            for i, (phase, t, total, fine, counts, notes, _) in enumerate(run.all):
                if phase == "before": continue
                usual, parts = run.ordinary(i)
                if total - usual <= read.LIMIT: continue
                over = sorted(((sum(v) - parts.get(x, 0.0), x) for x, v in fine.items()), reverse=True)
                steady = sum(o for o, x in over if x in STEADY)
                name = "everything slower at once" if steady > 0.5 * (total - usual) else over[0][1]
                if total - usual > 16:
                    big.append((phase == "loading", over[0][1], total - usual, os.path.basename(path)[:-7], phase, t, over[:3], {a: b for a, b in counts.items() if b and a != "nodes drawn"}, notes))
                if phase == "loading": continue
                c[name] += total - usual
                k[name] += t - last.get(name, -9) >= 0.5
                last[name] = t
                worst[name] = max(worst[name], total - usual)
            for name in c: cost[name][icao].append(c[name]); n[name][icao].append(k[name])
    print(f"\n## {kind}, after the release, by the finest part: ms over (hitches), the middle of the runs")
    print("| | " + " | ".join(icaos) + " | sum | worst |")
    rows = []
    for name in cost:
        mid = {a: low(cost[name][a] + [0] * (len(runs[a, kind]) - len(cost[name][a]))) for a in icaos}
        num = {a: low(n[name][a] + [0] * (len(runs[a, kind]) - len(n[name][a]))) for a in icaos}
        rows.append((sum(mid.values()), name, mid, num))
    for total, name, mid, num in sorted(rows, key=lambda r: (-r[0], -worst[r[1]])):
        print(f"| {name} | " + " | ".join(f"{mid[a]:.0f} ({num[a]:g})" for a in icaos) + f" | {total:.0f} | +{worst[name]:.0f} |")
for loading in (False, True):
    print(f"\n## frames more than 16 ms over, {'before' if loading else 'after'} the release")
    groups = defaultdict(list)
    for b in big:
        if b[0] == loading: groups[b[1]].append(b)
    for name, g in sorted(groups.items(), key=lambda kv: -max(b[2] for b in kv[1])):
        where = defaultdict(int)
        for b in g: where[b[3]] += 1
        print(f"{name}: {len(g)} frames, worst +{max(b[2] for b in g):.0f}; " + ", ".join(f"{k} x{v}" for k, v in where.items()))
        b = max(g, key=lambda b: b[2])
        print("    worst:", b[3], b[4], f"{b[5]:.1f} s", "; ".join(f"{x} {o:.1f}" for o, x in b[6]), b[7], b[8])
