"""Terrarium's PNG tiles as rows of heights, metres, by nothing but the standard library."""
import struct, zlib


def heights(data):
    at, idat, head, plte = 8, b"", None, None
    while at < len(data):
        n, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + n]
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"PLTE":
            plte = [tuple(body[i:i + 3]) for i in range(0, n, 3)]
        elif kind == b"IDAT":
            idat += body
        at += n + 12
    wide, tall, depth, colour, _, _, laced = head
    assert (wide, tall, laced) == (256, 256, 0) and (depth == 8 or colour == 3), head
    bands = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    step, line = max(1, bands * depth // 8), (wide * bands * depth + 7) // 8
    raw, prior, out = zlib.decompress(idat), bytearray(line), []
    for y in range(tall):
        f, row = raw[y * (line + 1)], bytearray(raw[y * (line + 1) + 1:(y + 1) * (line + 1)])
        for i in range(line):
            a, b, c = row[i - step] if i >= step else 0, prior[i], prior[i - step] if i >= step else 0
            if f == 1:
                p = a
            elif f == 2:
                p = b
            elif f == 3:
                p = (a + b) // 2
            elif f == 4:
                q = a + b - c
                p = min((abs(q - a), 0, a), (abs(q - b), 1, b), (abs(q - c), 2, c))[2]
            else:
                p = 0
            row[i] = (row[i] + p) & 255
        prior = row
        if colour == 3:
            per = 8 // depth
            index = [(row[x // per] >> (8 - depth * (x % per + 1))) & ((1 << depth) - 1) for x in range(wide)]
            rgb = [plte[i] for i in index]
        elif colour in (0, 4):
            rgb = [(row[x * bands],) * 3 for x in range(wide)]
        else:
            rgb = [tuple(row[x * bands:x * bands + 3]) for x in range(wide)]
        out.append([r * 256 + g + b / 256 - 32768 for r, g, b in rgb])
    return out
