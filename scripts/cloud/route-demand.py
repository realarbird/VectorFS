#!/usr/bin/env python3
"""Tiles a buildings area that follows the aircraft asks for in an hour of straight flight.

Pure geometry, no network (docs/design/buildings-along-the-route.md). The rule: the look-ahead
point is 3 z14 tile widths ahead along the track; when its tile leaves the area, the area becomes
the (2r+1) by (2r+1) z14 tiles round the tile 2 widths ahead, with the 3 by 3 z10 far-sea tiles
round that tile's z10 ancestor. It starts as the same shape round the airport. Counted: distinct
tiles asked for in the hour beyond the starting area, nothing cached.

    python3 scripts/cloud/route-demand.py
"""
import math

Z = 14
N = 1 << Z
AIRPORTS = {
    "KJAC": (43.6073, -110.7377),
    "KBOS": (42.3656, -71.0096),
    "KJFK": (40.6398, -73.7789),
    "KLAX": (33.9425, -118.4081),
    "EGLL": (51.4706, -0.4619),
    "RJTT": (35.5523, 139.7798),
}


def tile_xy(lat, lon):
    x = (lon + 180) / 360 * N
    y = (1 - math.log(math.tan(math.radians(lat)) + 1 / math.cos(math.radians(lat))) / math.pi) / 2 * N
    return x, y


def lat_of(y):
    return math.degrees(math.atan(math.sinh(math.pi * (1 - 2 * y / N))))


def km_per_tile(lat):
    return 40075.016686 * math.cos(math.radians(lat)) / N


def area(cx, cy, r):
    s = {(14, (cx + dx) % N, cy + dy) for dx in range(-r, r + 1) for dy in range(-r, r + 1)}
    fx, fy = cx >> 4, cy >> 4
    return s | {(10, (fx + dx) % 1024, fy + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)}


def hour(lat, lon, heading, knots, r, trigger=3, centre=2, step_s=1.0):
    x, y = tile_xy(lat, lon)
    start = area(int(x), int(y), r)
    region, seen, moves = start, set(start), 0
    ux, uy = math.sin(math.radians(heading)), -math.cos(math.radians(heading))
    for _ in range(int(3600 / step_s)):
        step = knots * 1.852 * step_s / 3600 / km_per_tile(lat_of(y))
        x, y = x + step * ux, y + step * uy
        if (14, int(x + trigger * ux) % N, int(y + trigger * uy)) not in region:
            region = area(int(x + centre * ux), int(y + centre * uy), r)
            seen |= region
            moves += 1
    return len(seen - start), moves


def main():
    for knots in (110, 150):
        for r in (4, 3):
            print(f"{knots} kt, {2 * r + 1} by {2 * r + 1} + 3 by 3 far sea: new tiles (moves) east / northeast / north")
            for icao, (lat, lon) in AIRPORTS.items():
                cells = [hour(lat, lon, h, knots, r) for h in (90, 45, 0)]
                print(f"  {icao} ({km_per_tile(lat):.2f} km a tile): " + "  ".join(f"{n:5d} ({m})" for n, m in cells))


if __name__ == "__main__":
    main()
