"""Fetches the map's tiles round gate 10's airports (docs/design/m8-below-sea-level.md): OpenStreetMap's water, from OpenFreeMap's
planet of 20 December 2026. The gate's own first run lists the tiles it wants.

fetch.py <list> <folder>: <list> has a tile a line, "x y" at zoom 14. Each goes to <folder>/<x>-<y>.pbf; one that's there isn't fetched again.
"""
import concurrent.futures as cf
import os
import subprocess
import sys

# Kept as the record of what was fetched on 27 December 2026. Not to be run again: OpenFreeMap's terms
# forbid collecting its tiles by a script (docs/cloud/COORDINATION.md, 28 December).
sys.exit("fetch.py: no script fetches tiles from OpenFreeMap; see docs/cloud/COORDINATION.md")
# Kept as the record of what was fetched on 27 December 2026. Not to be run again: OpenFreeMap's terms
# forbid collecting its tiles by a script (docs/cloud/COORDINATION.md, 28 December).
sys.exit("fetch.py: no script fetches tiles from OpenFreeMap; see docs/cloud/COORDINATION.md")
LIST, OUT = sys.argv[1:3]
URL = "https://tiles.openfreemap.org/planet/20261220_080001_pt/14/%s/%s.pbf"


def get(key):
    path = f"{OUT}/{key[0]}-{key[1]}.pbf"
    if os.path.exists(path):
        return ""
    r = subprocess.run(
        ["curl", "-sS", "--compressed", "--fail", "-m", "60", "--retry", "4", "-o", path + ".part", URL % key],
        capture_output=True,
    )
    if r.returncode:
        return f"{key} {r.stderr[-120:]}"
    os.rename(path + ".part", path)
    return ""


os.makedirs(OUT, exist_ok=True)
wanted = [tuple(line.split()) for line in open(LIST)]
with cf.ThreadPoolExecutor(8) as pool:
    failed = [v for v in pool.map(get, wanted) if v]
print(len(wanted), "tiles,", len(failed), "failed", *failed[:10], sep="\n")
