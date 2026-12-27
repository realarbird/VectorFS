"""The four candidates for the heading hold's law, on paper (m7-strip-heading-hold.md, "The gain at 55 kt").
The least steady lateral swing at run 219's 16 points and at run 234's two without the fin's fade.
Standard library only: python3 -I 241-heading-gain-linear.py
"""
import os
import runpy

HERE = os.path.dirname(os.path.abspath(__file__))
m = runpy.run_path(os.path.join(HERE, "101-heading-hold-linear.py"))
NOW = {**m["LAW"], "kp": 1.25}
LAWS = {
    "now": lambda kt: NOW,
    "A": lambda kt: {**NOW, "heading": 1.4 * min(1.0, kt / 90.0)},
    "B": lambda kt: {**NOW, "yaw": 1.2},
    "C": lambda kt: {**NOW, "heading": 1.0},
    "D": lambda kt: {**NOW, "kp": 0.9},
}
LINE = -0.15

read = lambda name: m["read"](os.path.join(HERE, name))
cases = [(c, c.name) for c in read("219-revision-2-hh6.txt")]
cases += [(c, c.name) for c in read("234-hh2-one-change.txt") if "fade" in c.name]
print("cases: %d" % len(cases))
worst = {k: -9.0 for k in LAWS}
print("%-34s" % "growth per s, period s" + "".join("%18s" % k for k in LAWS))
for case, name in cases:
    said = []
    for k, law in LAWS.items():
        swings = [x for x in m["modes"](m["closed"](case, law(case.said["kt"]))) if x[2] > 0.5]
        growth, period, _ = max(swings)
        worst[k] = max(worst[k], growth)
        said.append("%+.3f, %5.2f" % (growth, period))
    print("%-28s %3g kt" % (name[:28], case.said["kt"]) + "".join("%18s" % s for s in said))
print("%-34s" % "the worst" + "".join("%+18.3f" % worst[k] for k in LAWS))
passed = [k for k in "ABCD" if worst[k] <= LINE]
print("at %.2f or better everywhere: %s; the pick: %s" % (LINE, ", ".join(passed) or "none", passed[0] if passed else "none"))
