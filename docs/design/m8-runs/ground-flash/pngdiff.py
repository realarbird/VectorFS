"""How much two PNGs differ: pixels that differ, the mean and the largest step, of 255. usage: pngdiff.py A-DIR B-DIR"""
import os, struct, sys, zlib
def load(p):
    b = open(p, "rb").read(); i, data = 8, b""
    while i < len(b):
        n, kind = struct.unpack(">I4s", b[i:i+8])
        if kind == b"IHDR": w, h, depth, colour = struct.unpack(">IIBB", b[i+8:i+18])
        if kind == b"IDAT": data += b[i+8:i+8+n]
        i += 12 + n
    assert depth == 8; c = {2: 3, 6: 4}[colour]; raw = zlib.decompress(data); s = w * c; out = []; prev = bytearray(s)
    for y in range(h):
        f = raw[y*(s+1)]; line = bytearray(raw[y*(s+1)+1:(y+1)*(s+1)])
        if f == 1:
            for x in range(c, s): line[x] = (line[x] + line[x-c]) & 255
        elif f == 2:
            for x in range(s): line[x] = (line[x] + prev[x]) & 255
        elif f == 3:
            for x in range(s): line[x] = (line[x] + (((line[x-c] if x >= c else 0) + prev[x]) >> 1)) & 255
        elif f == 4:
            for x in range(s):
                a = line[x-c] if x >= c else 0; b_ = prev[x]; d = prev[x-c] if x >= c else 0
                q = a + b_ - d; pa, pb, pc = abs(q-a), abs(q-b_), abs(q-d)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b_ if pb <= pc else d)) & 255
        out.append(line); prev = line
    return w, h, c, out
if __name__ == "__main__":
    A, B = sys.argv[1:3]
    for n in sorted(os.listdir(A)):
        w, h, c, a = load(f"{A}/{n}"); _, _, _, b = load(f"{B}/{n}"); d = m = t = 0
        for y in range(h):
            if a[y] == b[y]: continue
            for x in range(0, w*c, c):
                if a[y][x:x+3] != b[y][x:x+3]:
                    v = max(abs(a[y][x+k] - b[y][x+k]) for k in range(3)); d += 1; m = max(m, v); t += v
        print(f"{os.path.basename(A)} {os.path.basename(B)} {n}: {100*d/(w*h):.3f}% of the pixels, largest {m}, mean over the picture {t/(w*h):.5f}")
