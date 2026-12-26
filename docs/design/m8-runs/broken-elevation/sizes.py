"""Asks how large every zoom-14 elevation tile by a runway is, without fetching any, and names the
smallest. A tile that's one color all over is 270 bytes. Terrarium's solid black, -32,768 m, is one.

    python3 -I sizes.py <by-runways.tsv> <work folder> > sizes.txt

It fetches only the tiles of 300 bytes or less, to tell black from level sea.
"""
import collections, hashlib, os, re, subprocess, sys

listed, work = sys.argv[1:]
URL = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%s/%s.png"
of = collections.defaultdict(list)
for line in open(listed, encoding="utf8"):
    icao, *tiles = line.rstrip("\n").split("\t")
    for t in tiles:
        of[t].append(icao)
os.makedirs(work, exist_ok=True)
tiles, size = sorted(of), {}
for turn in range(3):
    left = [t for t in tiles if t not in size]
    for i in range(0, len(left), 4000):
        with open(work + "/sizes.cfg", "w") as f:
            f.writelines(f'url = "{URL % tuple(t.split("-"))}"\n' for t in left[i:i + 4000])
        r = subprocess.run(["curl", "-sS", "-I", "--parallel", "--parallel-max", "16", "-m", "600", "-o", "/dev/null",
                            "-w", "SIZE %{url} %{http_code} %header{content-length}\n", "-K", work + "/sizes.cfg"],
                           capture_output=True, text=True)
        for m in re.finditer(r"SIZE \S+/14/(\d+)/(\d+)\.png (\d+) (\d*)", r.stdout):
            if m[3] == "200":
                size[f"{m[1]}-{m[2]}"] = int(m[4])
        print(f"# {len(size)} of {len(tiles)}", file=sys.stderr, flush=True)
print(f"# {len(tiles)} tiles by {len({a for v in of.values() for a in v})} airports, {len(tiles) - len(size)} not answered")
kinds = collections.Counter()
for t in sorted(size):
    if size[t] <= 300:
        body = subprocess.run(["curl", "-sS", "-m", "30", URL % tuple(t.split("-"))], capture_output=True).stdout
        kind = hashlib.sha256(body).hexdigest()[:12]
        kinds[kind] += 1
        print("small", t, size[t], kind, ",".join(of[t]), sep="\t")
print("# by content:", dict(kinds))
