"""Of the black tiles found by lines.py: the quarter of the zoom 13 tile over each, and how much of it is at or below 0 m."""
import sys, os, subprocess
import numpy as np
from PIL import Image
w = sys.argv[1]
ts = sorted({l.split("\t")[0] for l in open(w + "/small.txt")} | {t for l in open(w + "/airports.tsv") for t in l.rstrip("\n").split("\t")[1:]})
par = sorted({(int(t.split("-")[0]) // 2, int(t.split("-")[1]) // 2) for t in ts})
left = [p for p in par if not os.path.exists(f"{w}/cache/terrarium/13/{p[0]}/{p[1]}")]
open(w + "/p.cfg", "w").writelines(f'url = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/13/{x}/{y}.png"\noutput = "{w}/cache/terrarium/13/{x}/{y}"\n' for x, y in left)
if left: subprocess.run(["curl", "-sS", "--fail", "--create-dirs", "--parallel", "--parallel-max", "12", "--retry", "3", "-K", w + "/p.cfg"])
import math
low = none = 0
for t in ts:
    x, y = map(int, t.split("-"))
    a = np.asarray(Image.open(f"{w}/cache/terrarium/13/{x // 2}/{y // 2}").convert("RGB")).astype(float)
    a = (a[..., 0] * 256 + a[..., 1] + a[..., 2] / 256 - 32768)[y % 2 * 128:y % 2 * 128 + 128, x % 2 * 128:x % 2 * 128 + 128]
    n = (a <= 0).mean(); none += (a < -11500).any()
    if n > 0:
        low += 1
        lat = math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * (y + .5) / 16384)))); lon = (x + .5) / 16384 * 360 - 180
        print(f"{t}\t{lat:.3f} {lon:.3f}\t{n:.0%} at or below 0\tlowest {a.min():.1f}\thighest {a.max():.1f}")
print(len(ts), "black tiles,", low, "with ground at or below 0 m,", none, "with a post of no ground")
