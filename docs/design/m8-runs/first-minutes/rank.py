#!/usr/bin/env python3
"""The ranked list (docs/design/m8-first-minutes.md): rank.py FOLDER, holding ICAO-cold1.tsv.gz,
ICAO-warm1.tsv.gz and so on. For each cache: every name's cost per flight after the release, the
middle of the runs, summed over the airports; the same before the release; what the hitch frames'
extra milliseconds were spent on; and the ordinary frame's parts. Python's standard library only."""
import glob, os, sys
from collections import defaultdict
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read

folder = sys.argv[1]
runs = defaultdict(list)
for path in sorted(glob.glob(folder + "/*-*[0-9].tsv.gz")):
    icao, kind = os.path.basename(path).split(".")[0].split("-")
    runs[icao, kind[:-1]].append(read.Run(path))
airports = list(dict.fromkeys(k[0] for k in runs))


def low_middle(v):
    v = sorted(v)
    return v[len(v) // 2] if len(v) % 2 else sum(v[len(v) // 2 - 1:len(v) // 2 + 1]) / 2


for kind in ("cold", "warm"):
    for loading in (True, False):
        cost, count, worst, fine = defaultdict(dict), defaultdict(dict), defaultdict(float), defaultdict(float)
        for icao in airports:
            each = []
            for run in runs[icao, kind]:
                c, n, f = defaultdict(float), defaultdict(int), defaultdict(float)
                for h in run.hitches():
                    if (h["phase"] == "loading") != loading:
                        continue
                    c[h["name"]] += h["cost"]
                    n[h["name"]] += 1
                    worst[h["name"]] = max(worst[h["name"]], h["worst"])
                    for part, over in h["fine"].items():
                        f[part] += over
                each.append((c, n, f))
            for name in {x for c, _, _ in each for x in c}:
                cost[name][icao] = low_middle([c.get(name, 0.0) for c, _, _ in each])
                count[name][icao] = low_middle([n.get(name, 0) for _, n, _ in each])
            for part in {x for *_, f in each for x in f}:
                fine[part] += low_middle([f.get(part, 0.0) for *_, f in each])
        print(f"\n## {kind} cache, {'before' if loading else 'after'} the release: ms over the ordinary frame, and hitches, per flight")
        print("| | " + " | ".join(airports) + " | sum | worst |")
        for name in sorted(cost, key=lambda k: -sum(cost[k].values())):
            row = " | ".join(f"{cost[name].get(a, 0):.0f} ({count[name].get(a, 0):g})" for a in airports)
            print(f"| {name} | {row} | {sum(cost[name].values()):.0f} | +{worst[name]:.0f} |")
        print("spent on: " + ", ".join(f"{k} {v:.0f}" for k, v in sorted(fine.items(), key=lambda kv: -kv[1])[:16]))

print("\n## The ordinary frame, by part: the middle frame's ms, warm")
for icao in airports:
    for phase in ("standing", "taking off", "to the city", "over the city"):
        lengths, parts, over, n, secs = [], defaultdict(list), 0, 0, 0.0
        for run in runs[icao, "warm"]:
            f = [x for x in run.all if x[0] == phase]
            if not f:
                continue
            n, secs = n + len(f), secs + f[-1][1] - f[0][1]
            for x in f:
                lengths.append(x[2])
                over += x[2] > read.LIMIT
                for k, v in x[3].items():
                    parts[k].append(sum(v))
        if not n:
            continue
        lengths.sort()
        mid = {k: sorted(v + [0.0] * (n - len(v)))[n // 2] for k, v in parts.items()}
        top = ", ".join(f"{k} {v:.1f}" for k, v in sorted(mid.items(), key=lambda kv: -kv[1])[:8])
        print(f"{icao} {phase:13} {n / secs:4.0f}/s middle {lengths[n // 2]:5.1f} 99% {lengths[int(n * .99)]:5.1f} worst {lengths[-1]:5.1f} over 8 ms {100 * over / n:3.0f}% | {top}")
