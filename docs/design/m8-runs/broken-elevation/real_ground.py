"""Gate E4's 240 tiles: 20 at zoom 14 round each of twelve steep or deep places, picked from the map.

    python3 -I real_ground.py > real-ground.tsv            the list, a place's name then its tiles
    python3 -I real_ground.py <folder>                     fetches them there, as <x>-<y>.png
"""
import math, os, subprocess, sys

PLACES = [
    ("Yosemite", 37.735, -119.590), ("Zion's Narrows", 37.305, -112.947), ("Grand Canyon", 36.100, -112.100),
    ("Geiranger", 62.100, 7.150), ("Eiger", 46.577, 8.005), ("Dolomites", 46.619, 12.303),
    ("Everest", 27.985, 86.925), ("Na Pali", 22.170, -159.640), ("Moher", 52.970, -9.430),
    ("Milford Sound", -44.620, 167.860), ("Dead Sea", 31.500, 35.470), ("Danakil", 14.240, 40.300),
]
rows = []
for name, lat, lon in PLACES:
    r = math.radians(lat)
    x = int((lon + 180) / 360 * 16384)
    y = int((0.5 - math.log(math.tan(r) + 1 / math.cos(r)) / math.tau) * 16384)
    rows.append((name, [f"{x + dx}-{y + dy}" for dy in range(-2, 2) for dx in range(-2, 3)]))
if len(sys.argv) == 1:
    for name, tiles in rows:
        print(name, *tiles, sep="\t")
else:
    os.makedirs(sys.argv[1], exist_ok=True)
    for t in sorted({t for _, tiles in rows for t in tiles}):
        url = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%s/%s.png" % tuple(t.split("-"))
        subprocess.run(["curl", "-sS", "--fail", "-m", "60", "--retry", "4", "-o", f"{sys.argv[1]}/{t}.png", url], check=True)
