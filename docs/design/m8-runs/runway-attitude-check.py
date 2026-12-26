"""The closed form of m8-runway-start-attitude.md against run A's rows. Usage: python3 this.py run-a.txt

It's worked out from the airplane's numbers and the ground's heights under the wheels, both printed or
fixed here, and from nothing else that was flown."""
import math
import re
import sys
from collections import defaultdict

DRY, FUEL_X, FUEL_Z = 762.0 + 251.0, -0.12, 0.15
# Each wheel's place along and down, its radius and its spring: the nose, and the two mains as one.
NOSE, MAINS = (1.4, 1.02, 0.23, 75000.0), (-0.25, 1.08, 0.3, 200000.0)


def gravity(lat):
    s = math.sin(math.radians(lat)) ** 2
    return 9.7803253359 * (1 + 0.00193185265241 * s) / math.sqrt(1 - 0.00669437999013 * s)


def stand(fuel, lat, ground_nose, ground_mains):
    """The pitch over the level, degrees, and the CG's height over the ground under it."""
    mass = DRY + fuel
    cx, cz = FUEL_X * fuel / mass, FUEL_Z * fuel / mass
    weight = mass * gravity(lat)
    wheels = [(x - cx, z - cz, r, k) for x, z, r, k in (NOSE, MAINS)]
    grounds = (ground_nose, ground_mains)
    pitch = 0.0
    for _ in range(60):
        s, c = math.sin(pitch), math.cos(pitch)
        ahead = [x * c + z * s for x, z, _, _ in wheels]
        nose = -ahead[1] * weight / (ahead[0] - ahead[1])
        sink = [load / w[3] for load, w in zip((nose, weight - nose), wheels)]
        # The CG's height that each wheel asks for.
        asks = [g + r - d - x * s + z * c for (x, z, r, _), d, g in zip(wheels, sink, grounds)]
        off = asks[0] - asks[1]
        # A higher pitch raises the nose wheel: it moves the two heights apart by the wheelbase.
        pitch += off / (ahead[0] - ahead[1])
        if abs(off) < 1e-13:
            break
    return math.degrees(pitch), asks[1]


def main():
    rows = defaultdict(list)
    for line in open(sys.argv[1], encoding="utf-8"):
        m = re.match(
            r"(\w+ \S+), (\S+), (\w+): fuel ([\d.]+) kg, lat ([-\d.]+)°; ground nose (\S+) left (\S+) right (\S+) m; "
            r"first 2 s: pitch (\S+) to (\S+)°, height (\S+) to (\S+) m; "
            r"10 to 15 s: pitch (\S+) ± (\S+)°, height (\S+) ± (\S+) m",
            line,
        )
        if not m:
            continue
        v = [float(x) for x in m.groups()[3:]]
        pitch, height = stand(v[0], v[1], v[2], (v[3] + v[4]) / 2)
        slope = math.degrees(math.atan((v[2] - (v[3] + v[4]) / 2) / 1.65))
        rows[m[2], m[3]].append((m[1], v[9] - pitch, v[11] - height, v[10], v[5:9], pitch, slope))
    for (who, start), r in rows.items():
        off, high = [x[1] for x in r], [x[2] for x in r]
        mean = sum(off) / len(off)
        spread = math.sqrt(sum((x - mean) ** 2 for x in off) / len(off))
        print(f"{who} {start}, {len(r)} runways, slopes {min(x[6] for x in r):+.2f} to {max(x[6] for x in r):+.2f}°:")
        print(f"  settled less the formula: pitch {min(off):+.3f} to {max(off):+.3f}°, mean {mean:+.3f}, spread {spread:.3f}; "
              f"height {1000 * min(high):+.2f} to {1000 * max(high):+.2f} mm")
        print(f"  rocks by ± {max(x[3] for x in r):.3f}° at most between 10 and 15 s")
        print(f"  today, first 2 s: the nose drops {-max(x[4][0] for x in r):.2f} to {-min(x[4][0] for x in r):.2f}°, "
              f"the CG {-1000 * max(x[4][2] for x in r):.0f} to {-1000 * min(x[4][2] for x in r):.0f} mm")
        worst = max(r, key=lambda x: abs(x[1]))
        print(f"  worst: {worst[0]}, formula {worst[5]:+.3f}°, off by {worst[1]:+.3f}°")


main()
