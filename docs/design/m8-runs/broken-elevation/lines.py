"""Sizes of zoom-14 tiles on and beside the 5-degree lines of Europe, by HEAD alone: how many are the 270-byte black tile."""
import math, re, subprocess, sys, collections
N = 1 << 14
col = lambda lon: (lon + 180) / 360 * N
row = lambda lat: (0.5 - math.asinh(math.tan(math.radians(lat))) / (2 * math.pi)) * N
URL = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%d/%d.png"
want = {}
for lat in (40, 45, 60, 65, 70):
    for x in range(int(col(5)), int(col(30)), 6):
        for d in (-1, 0, 1):
            want.setdefault((x, int(row(lat)) + d), f"parallel {lat}, {'%+d' % d}")
for lon in (5, 10, 15, 20, 25, 30):
    for a, b in ((59.2, 70.8), (40.2, 58.8)):
        for y in range(int(row(b)), int(row(a)), 8):
            for d in (-1, 0, 1):
                want.setdefault((int(col(lon)) + d, y), f"meridian {lon} {'north' if a > 59 else 'south'} of 59, {'%+d' % d}")
keys = sorted(want)
cfg = sys.argv[1] + "/lines.cfg"
size = {}
for turn in range(3):
    left = [k for k in keys if k not in size]
    if not left: break
    open(cfg, "w").writelines(f'url = "{URL % k}"\n' for k in left)
    r = subprocess.run(["curl", "-sS", "-I", "--parallel", "--parallel-max", "16", "-m", "500", "-o", "/dev/null", "-w",
                        "SIZE %{url} %{http_code} %header{content-length}\n", "-K", cfg], capture_output=True, text=True)
    for m in re.finditer(r"SIZE \S+/14/(\d+)/(\d+)\.png (\d+) (\d*)", r.stdout):
        if m[3] == "200": size[int(m[1]), int(m[2])] = int(m[4])
print("asked", len(keys), "answered", len(size))
n, small = collections.Counter(), collections.Counter()
for k in size:
    n[want[k]] += 1
    small[want[k]] += size[k] == 270
for w in sorted(n): print(f"{w}\t{small[w]} of {n[w]}")
open(sys.argv[1] + "/small.txt", "w").writelines(f"{k[0]}-{k[1]}\t{want[k]}\n" for k in keys if size.get(k) == 270)
