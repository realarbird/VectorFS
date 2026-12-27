"""Does a guide rock at low speed as the heading hold did, on paper (m7-strip-guide-swing.md).
Runs 219's and 256's matrices, with the track in place of the heading and the way back to the line.
Standard library only: python3 -I 309-the-guide-on-paper.py
"""
import math
import os
import runpy
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
m = runpy.run_path(os.path.join(HERE, "101-heading-hold-linear.py"))
N, DT, ROLL, YAW, V, P, R = (m[k] for k in ("N", "DT", "ROLL", "YAW", "V", "P", "R"))
CLOSES_S, G = 20.0, 9.80665
slope = lambda kt: 0.85 + 0.55 * min(1.0, max(0.0, (kt - 55.0) / 10.0))
law = lambda heading: {**m["LAW"], "kp": 1.25, "heading": heading}


def track(case):
    """The track's row, still air and level flight: heading + sideslip - sin(alpha) * bank. The bank is the
    sensor's: 308 took the turn about the airplane's own axis for it, and failed its check."""
    sin = math.sin(math.radians(case.said["alpha"]))
    return [h + b - sin * bank for bank, h, b in zip(case.c[0], case.c[1], case.c[2])]


def follows(case, gain, back=True):
    """The loop closed as guide.rs closes it: 101's, with the track's row, and one state more, how far
    off the line it is over the ground speed, in seconds."""
    kept, row, which = case.c, track(case), law(gain)
    case.c = [kept[0], row, kept[2], kept[3]]
    z = m["closed"](case, which)
    case.c = kept
    if not back:
        return z
    size, m_ = len(z), len(case.tau)
    integral, last = N + m_, N + m_ + 1
    error = -gain / CLOSES_S
    aileron = (which["kp"] + which["ki"] * DT + which["kd"] / DT) * error
    # The last error's column is the ailerons' own effect, times -kd / DT.
    for i in range(size):
        z[i].append(z[i][last] * (-DT / which["kd"]) * aileron if i < N + m_ else 0.0)
    z[integral][size], z[last][size] = DT * error, error
    z.append([DT * row[j] if j < N else 0.0 for j in range(size)] + [1.0])
    return z


def slowest(z):
    swings = [x for x in m["modes"](z) if x[2] > 0.5]
    return max(swings)[:2] if swings else (-9.0, 0.0)


cases = [c for f in ("219-revision-2-hh6.txt", "256-heading-gain-line-matrices.txt")
         for c in m["read"](os.path.join(HERE, f)) if c.name.startswith("strips")]
assert len(cases) == 20, len(cases)
cases.sort(key=lambda c: (c.name, c.said["kt"]))

print("The track's row by the matrices: its rate for a unit of roll rate, of yaw rate, and of bank over g / V")
bad = 0
for case in cases:
    row = track(case)
    rate = lambda j: sum(row[i] * case.a[i][j] for i in range(N))
    p, r, b = rate(P), rate(R), rate(ROLL) / (G / case.said["tas"])
    ok = abs(p) < 0.05 and abs(r) < 0.05 and abs(b - 1.0) < 0.1
    bad += not ok
    print("%-14s %4g kt  %+.4f  %+.4f  %.4f%s" % (case.name, case.said["kt"], p, r, b, "" if ok else "  WRONG"))
print("the row: %s" % ("right in all" if not bad else "wrong in %d" % bad))

LAWS = (
    ("heading 1.4", lambda c, k: m["closed"](c, law(1.4))),
    ("heading, line", lambda c, k: m["closed"](c, law(slope(k)))),
    ("guide 1.4", lambda c, k: follows(c, 1.4)),
    ("guide, line", lambda c, k: follows(c, slope(k))),
    ("1.4, no way back", lambda c, k: follows(c, 1.4, False)),
)
print("\nThe slowest swing: growth per s, period s")
print("%-22s" % "" + "".join("%18s" % name for name, _ in LAWS))
rocks = []
for case in cases:
    kt, said = case.said["kt"], []
    for name, closed in LAWS:
        growth, period = slowest(closed(case, kt))
        said.append("%+.3f, %5.2f" % (growth, period))
        if name.startswith("guide") and growth > -0.1:
            rocks.append("%s, %s %g kt" % (name, case.name, kt))
    print("%-14s %4g kt" % (case.name, kt) + "".join("%18s" % s for s in said))
print("a guide's swing slower than 0.1 per s: " + ("; ".join(rocks) or "none"))
sys.exit(bad != 0)
