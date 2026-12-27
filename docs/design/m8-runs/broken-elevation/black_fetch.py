"""Puts black tiles, those round them and the tiles over the black ones into a cache folder as the app keeps them, and writes the lists."""
import collections, hashlib, os, subprocess, sys
sizes, small, work = sys.argv[1:]
by = collections.defaultdict(list)
for l in open(sizes, encoding="utf8"):
    if l.startswith("small"):
        _, t, _, _, names = l.rstrip("\n").split("\t")
        for n in names.split(","): by[n].append(t)
open(work + "/airports.tsv", "w").writelines("\t".join([n] + ts) + "\n" for n, ts in sorted(by.items()))
known = {t for ts in by.values() for t in ts}
fresh = [l.split("\t")[0] for l in open(small)]
fresh = sorted((t for t in fresh if t not in known), key=lambda t: hashlib.sha256(t.encode()).hexdigest())[:200]
open(work + "/fresh.tsv", "w").writelines(f"line-{t}\t{t}\n" for t in fresh)
keys = set()
for t in known | set(fresh):
    x, y = map(int, t.split("-"))
    keys.add((13, x // 2, y // 2))
    keys |= {(14, x + dx, y + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)}
for turn in range(3):
    left = [k for k in sorted(keys) if not os.path.exists(f"{work}/cache/terrarium/{k[0]}/{k[1]}/{k[2]}")]
    if not left: break
    with open(work + "/fetch.cfg", "w") as f:
        for z, x, y in left:
            f.write(f'url = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{z}/{x}/{y}.png"\noutput = "{work}/cache/terrarium/{z}/{x}/{y}"\n')
    subprocess.run(["curl", "-sS", "--fail", "--create-dirs", "--parallel", "--parallel-max", "12", "--retry", "4", "-m", "900", "-K", work + "/fetch.cfg"])
print(len(by), "airports", len(known), "tiles", len(fresh), "fresh", len(keys), "in all", len(left), "left at the last look")
