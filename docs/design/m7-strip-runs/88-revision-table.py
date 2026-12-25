"""The NACA 2412's rows after 20.499168° and before 110°, for m7-strip-profile-revision.md, part A.

Reads the profile's own table (m7-strip-profile.rs, before the revision) and prints the rows that
change, ready to paste. Standard library only: python3 88-revision-table.py <the old profile.rs>
"""
import math
import re
import sys

PULL = [(26.0, -0.02), (45.0, -0.025), (60.0, -0.05), (72.5, -0.08), (90.0, -0.08)]

text = open(sys.argv[1], encoding="utf-8").read()
table = text[text.index("const NACA_2412: [[f64; 4]; 142]") :]
rows = [
    [float(v) for v in m]
    for m in re.findall(r"^    \[(-?[\d.]+), (-?[\d.e-]+), (-?[\d.e-]+), (-?[\d.e-]+)\],", table, re.M)[:142]
]
assert rows[0][0] == -180.0 and rows[-1][0] == 180.0


def chord(deg, cl, cd):
    """(normal, along the chord and positive aft)."""
    s, c = math.sin(math.radians(deg)), math.cos(math.radians(deg))
    return cl * c + cd * s, cd * c - cl * s


def linear(nodes, x):
    (x0, y0), (x1, y1) = next(p for p in zip(nodes, nodes[1:]) if x <= p[1][0])
    return y0 + (y1 - y0) * (x - x0) / (x1 - x0)


stall = next(r for r in rows if r[0] == 20.499168)
at_26 = next(r for r in rows if r[0] == 26.0)
plate = next(r for r in rows if r[0] == 90.0)[2]
s, c = math.sin(math.radians(26.0)), math.cos(math.radians(26.0))
let_go = (PULL[0][1] + at_26[1] * s) / c  # the drag at 26° whose force along the chord is −0.02
b2 = (let_go - plate * s * s) / c
start = chord(*stall[:3])[1]
for deg, cl, cd, cm in rows:
    if not 20.499168 < deg < 110.0:
        continue
    s, c = math.sin(math.radians(deg)), math.cos(math.radians(deg))
    if deg <= 26.0:
        force = linear([(stall[0], start), PULL[0]], deg)
        drag, why = (force + cl * s) / c, "the pull let go"
    else:
        if deg <= 90.0:
            normal = chord(deg, cl, plate * s * s + b2 * c)[0]
            force, why = linear(PULL, deg), "Viterna-Corrigan from 26°, the measured pull"
        else:
            normal, plates = chord(deg, cl, cd)
            force = -0.08 + (plates + 0.08) * (deg - 90.0) / 20.0
            why = "the flat plate, the pull running out by 110°"
        cl, drag = normal * c - force * s, normal * s + force * c
    print(f"    [{deg!r}, {cl!r}, {drag!r}, {cm!r}], // {why}")
