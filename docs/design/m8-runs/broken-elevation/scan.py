"""Fetches the zoom-14 elevation tiles by the runways of some of the airports, a batch at a time, runs
broken_ground.rs's `what_the_mend_leaves` over each batch, and keeps only the tiles it names.

    python3 -I scan.py <by-runways.tsv> <pick> <work folder> <kept folder> <test binary> [zoom] > scan.txt

<by-runways.tsv> is what `list_the_tiles_by_runways` writes. <pick> is `a:b`, the airports from a to b
in the order of the SHA-256 of their codes, so a later run can take others. <zoom>, 14 if it isn't
given, takes the tiles over those at a lower one.
"""
import hashlib, os, subprocess, sys

listed, pick, work, kept, binary = sys.argv[1:6]
zoom = int(sys.argv[6]) if len(sys.argv) > 6 else 14
URL = f"https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{zoom}/%s/%s.png"
rows = [l.rstrip("\n").split("\t") for l in open(listed, encoding="utf8")]
rows.sort(key=lambda r: hashlib.sha256(r[0].encode()).hexdigest())
a, b = map(int, pick.split(":"))
rows = rows[a:b]
up = lambda t: "-".join(str(int(v) >> (14 - zoom)) for v in t.split("-"))
tiles = sorted({up(t) for r in rows for t in r[1:]})
print(f"# airports {a} to {b} of the hash's order: {len(rows)}, {len(tiles)} tiles at zoom {zoom}", flush=True)
os.makedirs(work, exist_ok=True); os.makedirs(kept, exist_ok=True)
read = missing = 0
for i in range(0, len(tiles), 1500):
    batch = tiles[i:i + 1500]
    with open(work + "/urls", "w") as f:
        for t in batch:
            f.write(f'url = "{URL % tuple(t.split("-"))}"\noutput = "{work}/{t}.png"\n')
    subprocess.run(["curl", "-sS", "--fail", "--parallel", "--parallel-max", "12", "--retry", "4",
                    "-m", "900", "-K", work + "/urls"], stderr=subprocess.DEVNULL)
    got = [t for t in batch if os.path.exists(f"{work}/{t}.png")]
    for t in set(batch) - set(got):
        print("missing\t" + t); missing += 1
    r = subprocess.run([binary, "what_the_mend_leaves", "--ignored", "--nocapture"], capture_output=True,
                       text=True, env={**os.environ, "VFS_PITS_TILES": work, "VFS_PITS_ZOOM": str(zoom)})
    assert r.returncode == 0, r.stdout[-500:] + r.stderr[-500:]
    named = [l[l.index("tile\t"):] for l in r.stdout.splitlines() if "tile\t" in l]
    for l in named:
        print(l)
        t = l.split("\t")[1]
        os.replace(f"{work}/{t}.png", f"{kept}/{t}.png")
    for t in got:
        if os.path.exists(f"{work}/{t}.png"):
            os.remove(f"{work}/{t}.png")
    read += len(got)
    print(f"# {read} read, {missing} missing", file=sys.stderr, flush=True); sys.stdout.flush()
