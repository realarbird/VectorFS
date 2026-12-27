"""Runs broken_ground.rs's `what_it_mends`, built before the fix and after it, over the same zoom-14 tiles.

    python3 -I gates.py <by-runways.tsv> <pick> <work> <kept> <before binary> <after binary> <out>

<pick> is a:b, the airports from a to b in scan.py's order, or codes joined by commas. With a:b the airports of
m8-runs/low-ground/airports-2.tsv are left out, since their tiles have been read. Writes <out>-before.txt and
<out>-after.txt for witness.py, and keeps the tiles whose hash the fix changes or that have anything left.
"""
import hashlib, os, subprocess, sys

listed, pick, work, kept, old, new, out = sys.argv[1:]
here = os.path.dirname(os.path.abspath(__file__))
rows = [l.rstrip("\n").split("\t") for l in open(listed, encoding="utf8")]
if ":" in pick:
    rows.sort(key=lambda r: hashlib.sha256(r[0].encode()).hexdigest())
    a, b = map(int, pick.split(":"))
    spent = {l.split("\t")[1] for l in open(here + "/../low-ground/airports-2.tsv", encoding="utf8")}
    rows = [r for r in rows[a:b] if r[0] not in spent]
else:
    rows = [r for r in rows if r[0] in pick.split(",")]
tiles = sorted({t for r in rows for t in r[1:]})
print(f"# {len(rows)} airports, {len(tiles)} tiles", flush=True)
for d in (work, kept):
    os.makedirs(d, exist_ok=True)
files = [open(f"{out}-{w}.txt", "w") for w in ("before", "after")]
for i in range(0, len(tiles), 1500):
    batch = tiles[i:i + 1500]
    with open(work + ".urls", "w") as f:
        for t in batch:
            url = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%s/%s.png" % tuple(t.split("-"))
            f.write(f'url = "{url}"\noutput = "{work}/{t}.png"\n')
    subprocess.run(["curl", "-sS", "--fail", "--parallel", "--parallel-max", "12", "--retry", "4", "-m", "900", "-K",
                    work + ".urls"], stderr=subprocess.DEVNULL)
    got = [t for t in batch if os.path.exists(f"{work}/{t}.png")]
    seen = []
    for binary, f in zip((old, new), files):
        r = subprocess.run([binary, "what_it_mends", "--ignored", "--nocapture"], capture_output=True, text=True,
                           stdin=subprocess.DEVNULL, env={**os.environ, "VFS_PITS_TILES": work})
        assert r.returncode == 0, r.stderr[-500:]
        lines = []
        for l in r.stdout.splitlines():
            # The first line comes after the test's own name.
            at = min((l.find(k) for k in ("hash\t", "mend\t", "left\t") if k in l), default=-1)
            if at >= 0:
                lines.append(l[at:])
        f.write("\n".join(lines) + "\n")
        seen.append({l.split("\t")[1]: l.split("\t")[2] for l in lines if l.startswith("hash")})
        last = {l.split("\t")[1] for l in lines if l.startswith("left")}
    assert set(seen[0]) == set(seen[1]) == set(got)
    for t in got:
        if seen[0][t] != seen[1][t] or t in last:
            os.replace(f"{work}/{t}.png", f"{kept}/{t}.png")
        else:
            os.remove(f"{work}/{t}.png")
    print(f"# {i + len(batch)} asked, {len(batch) - len(got)} missing in this batch", flush=True)
