"""The middle lines of the map's canals, rivers and ditches at the listed airports, which the game's
own reader leaves out, as points every 20 m or so: airport, class, name, and the point in pixels of
zoom 14 (256 to a tile). For low_ground.rs's `the_dry_map_against_the_maps_water`.

    python3 -I waterways.py <airports.tsv> <tiles folder> > waterways.tsv
"""
import math, sys

def varint(b, i):
    v = s = 0
    while True:
        c = b[i]; i += 1
        v |= (c & 127) << s; s += 7
        if c < 128: return v, i

def fields(b):
    i = 0
    while i < len(b):
        k, i = varint(b, i)
        n, w = k >> 3, k & 7
        if w == 0: v, i = varint(b, i)
        elif w == 2:
            l, i = varint(b, i); v = b[i:i + l]; i += l
        elif w == 1: v = b[i:i + 8]; i += 8
        elif w == 5: v = b[i:i + 4]; i += 4
        else: raise ValueError(w)
        yield n, v

def packed(b):
    i, out = 0, []
    while i < len(b):
        v, i = varint(b, i); out.append(v)
    return out

def lines(geometry):
    g, i, x, y, out = packed(geometry), 0, 0, 0, []
    while i < len(g):
        op, n = g[i] & 7, g[i] >> 3; i += 1
        if op == 7: continue
        for _ in range(n):
            x += (g[i] >> 1) ^ -(g[i] & 1); y += (g[i + 1] >> 1) ^ -(g[i + 1] & 1); i += 2
            if op == 1: out.append([(x, y)])
            else: out[-1].append((x, y))
    return out

def waterways(data):
    for n, layer in fields(data):
        if n != 3: continue
        got = list(fields(layer))
        if next(v for k, v in got if k == 1) != b"waterway": continue
        keys = [v.decode() for k, v in got if k == 3]
        values = [next((w for _, w in fields(v)), b"") for k, v in got if k == 4]
        extent = next((v for k, v in got if k == 5), 4096)
        for k, f in got:
            if k != 2: continue
            f = dict(fields(f))
            t = packed(f.get(2, b""))
            tags = {keys[a]: values[b] for a, b in zip(t[::2], t[1::2])}
            text = lambda k: tags[k].decode("utf8", "replace") if isinstance(tags.get(k), bytes) else ""
            if f.get(3) == 2 and text("brunnel") != "tunnel":
                yield text("class"), text("name").replace("\t", " "), extent, lines(f[4])

def main(listed, folder):
    for row in open(listed, encoding="utf8"):
        _, icao, _, box = row.rstrip("\n").split("\t")
        x0, y0, x1, y1 = map(int, box.split())
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                lat = math.atan(math.sinh(math.pi * (1 - 2 * (y + 0.5) / 16384)))
                pixel = 40075016.686 * math.cos(lat) / 16384 / 256
                for cls, name, extent, parts in waterways(open(f"{folder}/{x}-{y}.pbf", "rb").read()):
                    to = 256 / extent
                    for part in parts:
                        for a, b in zip(part, part[1:]):
                            n = max(1, round(math.dist(a, b) * to * pixel / 20))
                            for i in range(n):
                                u = [(p + (q - p) * (i + 0.5) / n) * to for p, q in zip(a, b)]
                                if all(0 <= v < 256 for v in u):
                                    print(icao, cls, name, f"{x * 256 + u[0]:.2f}", f"{y * 256 + u[1]:.2f}", sep="\t")

main(*sys.argv[1:])
