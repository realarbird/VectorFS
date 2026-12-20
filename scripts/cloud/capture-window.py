#!/usr/bin/env python3
"""Whether a flight down a final moves the buildings area off the airport's region.

Pure geometry (docs/design/buildings-along-the-route.md). For every runway of the six airports,
from 3 nm before the threshold (where --capture-flight starts) to LIMIT metres past it, along the
runway, the look-ahead point 3 z14 tile widths ahead must stay in the 9 by 9 z14 tiles round the
airport's reference point. Prints the farthest it gets, in tiles from the middle (4 is the
9 by 9's outer ring).

    python3 scripts/cloud/capture-window.py crates/vfs-world/src/airport_data.rs 1500
"""
import math
import re
import sys

Z = 14
N = 1 << Z
ICAOS = ["KJAC", "KBOS", "KJFK", "KLAX", "EGLL", "RJTT"]


def tile_xy(lat, lon):
    x = (lon + 180) / 360 * N
    y = (1 - math.log(math.tan(math.radians(lat)) + 1 / math.cos(math.radians(lat))) / math.pi) / 2 * N
    return x, y


def airports(src):
    out = {}
    for block in re.split(r"\n        Airport \{", src)[1:]:
        icao = re.search(r'icao: "(\w+)"', block).group(1)
        lat = float(re.search(r"\n\s+lat: ([-\d.]+) \* DEG", block).group(1))
        lon = float(re.search(r"\n\s+lon: ([-\d.]+) \* DEG", block).group(1))
        runways = []
        for rb in re.findall(r"RawRunway \{(.*?)\}", block, re.S):
            field = lambda k: re.search(rf"\b{k}: ([-\w.\"]+)", rb).group(1)
            runways.append((field("id").strip('"'), float(field("lat")), float(field("lon")),
                            float(field("end_lat")), float(field("end_lon")), float(field("displaced"))))
        out[icao] = (lat, lon, runways)
    return out


def main():
    data = airports(open(sys.argv[1]).read())
    limit = float(sys.argv[2])
    ok = True
    for icao in ICAOS:
        lat, lon, runways = data[icao]
        cx, cy = map(int, tile_xy(lat, lon))
        worst = (0, "")
        for rid, la, lo, end_la, end_lo, displaced in runways:
            ax, ay = tile_xy(la, lo)
            bx, by = tile_xy(end_la, end_lo)
            d = math.hypot(bx - ax, by - ay)
            ux, uy = (bx - ax) / d, (by - ay) / d
            metres = 40075016.686 * math.cos(math.radians(la)) / N
            before, after = (3 * 1852 - displaced) / metres, limit / metres
            for i in range(1001):
                s = -before + (before + after) * i / 1000
                lx, ly = ax + ux * (s + 3), ay + uy * (s + 3)
                out = max(abs(int(lx) - cx), abs(int(ly) - cy))
                if out > worst[0]:
                    worst = (out, f"{rid}, {s * metres / 1000:+.1f} km from the threshold")
        ok &= worst[0] <= 4
        print(f"{icao}: look-ahead at most {worst[0]} tiles from the middle ({worst[1]})")
    print("stays in every airport's 9 by 9" if ok else "MOVES somewhere")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
