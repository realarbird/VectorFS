"""Gates E3, E4 and E5 of m8-broken-elevation.md, written before the fix.

    python3 witness.py <before.txt> <after.txt> <folder for zoom 12 tiles>

<before.txt> and <after.txt> are what `what_it_mends` (broken_ground.rs) prints over the same tiles, before the fix
and after it. A changed pixel is one whose mended height differs between them. Each is held against the zoom 12
tile over it, decoded here (png.py), at the middle of the zoom 14 pixel and between that tile's pixels. A pixel
within three zoom 12 pixels of a false height in that tile is left out, and counted: a false height is one
outside -11,500 to 9,000 m, or under -50 m and more than 45 m below both its neighbours along any axis.
"""
import collections, math, os, statistics, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import png

before, after, folder = sys.argv[1:]
os.makedirs(folder, exist_ok=True)


def read(path):
    hashes, pixels = {}, collections.defaultdict(dict)
    for line in open(path):
        f = line.rstrip("\n").split("\t")
        if f[0] == "hash":
            hashes[f[1]] = f[2]
        elif f[0] == "mend":
            pixels[f[1]][int(f[2]), int(f[3])] = (float(f[4]), float(f[5]))
    return hashes, pixels


def false(h, x, y):
    v = h[y][x]
    if not -11500 <= v <= 9000:
        return True
    if v >= -50 or not (0 < x < 255 and 0 < y < 255):
        return False
    return any(min(h[y - b][x - a], h[y + b][x + a]) - v > 45 for a, b in ((1, 0), (0, 1), (1, 1), (1, -1)))


over = {}


def zoom12(x, y):
    if (x, y) not in over:
        path = f"{folder}/12-{x}-{y}.png"
        if not os.path.exists(path):
            url = f"https://elevation-tiles-prod.s3.amazonaws.com/terrarium/12/{x}/{y}.png"
            subprocess.run(["curl", "-sS", "--fail", "-m", "60", "--retry", "4", "-o", path, url], check=True)
        h = png.heights(open(path, "rb").read())
        over[x, y] = h, {(a, b) for b in range(256) for a in range(256) if false(h, a, b)}
    return over[x, y]


(h0, p0), (h1, p1) = read(before), read(after)
assert h0.keys() == h1.keys(), "not the same tiles"
moved = sorted(t for t in h0 if h0[t] != h1[t])
print(f"{len(h0)} tiles, {len(moved)} changed by the new steps ({100 * len(moved) / len(h0):.2f}%)")
near = left = total = 0
for t in moved:
    x, y = map(int, t.split("-"))
    change = {}
    for at in set(p0[t]) | set(p1[t]):
        # One that only one of them mended had its served height in the other.
        served = (p0[t].get(at) or p1[t].get(at))[0]
        a, b = p0[t].get(at, (0, served))[1], p1[t].get(at, (0, served))[1]
        if a != b:
            change[at] = served, a, b
    ground, bad = zoom12(x >> 2, y >> 2)
    off, out = [], 0
    for (px, py), (_, _, now) in change.items():
        u, v = ((x & 3) * 256 + px + 0.5) / 4 - 0.5, ((y & 3) * 256 + py + 0.5) / 4 - 0.5
        if any(abs(a - u) <= 3 and abs(b - v) <= 3 for a, b in bad):
            out += 1
            continue
        u, v = min(max(u, 0), 255), min(max(v, 0), 255)
        a, b = min(int(u), 254), min(int(v), 254)
        f, g = u - a, v - b
        want = (ground[b][a] * (1 - f) + ground[b][a + 1] * f) * (1 - g) + (ground[b + 1][a] * (1 - f) + ground[b + 1][a + 1] * f) * g
        off.append(abs(now - want))
    was, now = [c[1] for c in change.values()], [c[2] for c in change.values()]
    near += sum(o <= 30 for o in off)
    total += len(off)
    left += out
    print(f"changed\t{t}\t{len(change)} pixels\twere {min(was):.0f} to {max(was):.0f}\tare {min(now):.0f} to {max(now):.0f}\t"
          f"off zoom 12 by {statistics.median(off):.1f} in the middle, {max(off):.1f} at most" if off else
          f"changed\t{t}\t{len(change)} pixels\twere {min(was):.0f} to {max(was):.0f}\tare {min(now):.0f} to {max(now):.0f}", f"left out {out}", sep="\t")
print(f"E3: {near} of {total} within 30 m of zoom 12 ({100 * near / max(total, 1):.1f}%, limit 99), {left} left out")
