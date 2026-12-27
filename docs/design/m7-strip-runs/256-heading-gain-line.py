"""The straight line for the heading's gain, on paper (m7-strip-heading-hold.md, "One more law").
Run 241's 18 points, and run 256's matrices at 57.5 and 62.5 kt with the fin's fade and without it.
Standard library only: python3 -I 256-heading-gain-line.py
"""
import os
import runpy

HERE = os.path.dirname(os.path.abspath(__file__))
m = runpy.run_path(os.path.join(HERE, "101-heading-hold-linear.py"))
NOW = {**m["LAW"], "kp": 1.25}
LAWS = {
    "now": lambda kt: NOW,
    "A": lambda kt: {**NOW, "heading": 1.4 * min(1.0, kt / 90.0)},
    "E, the line": lambda kt: {**NOW, "heading": 0.85 + 0.55 * min(1.0, max(0.0, (kt - 55.0) / 10.0))},
}
LINE = -0.15

read = lambda name: m["read"](os.path.join(HERE, name))
cases = read("219-revision-2-hh6.txt")
cases += [c for c in read("234-hh2-one-change.txt") if "fade" in c.name]
assert len(cases) == 18, len(cases)
new = read("256-heading-gain-line-matrices.txt")
assert len(new) == 8, len(new)
cases = sorted(cases + new, key=lambda c: (c.name, c.said["kt"]))
print("cases: %d; growth per s, period s" % len(cases))
print("%-34s" % "" + "".join("%18s" % k for k in LAWS))
worst, failed = {k: -9.0 for k in LAWS}, []
for case in cases:
    said = []
    for k, law in LAWS.items():
        swings = [x for x in m["modes"](m["closed"](case, law(case.said["kt"]))) if x[2] > 0.5]
        growth, period, _ = max(swings)
        worst[k] = max(worst[k], growth)
        said.append("%+.3f, %5.2f" % (growth, period))
        if k.startswith("E") and growth > LINE:
            failed.append("%s %g kt" % (case.name, case.said["kt"]))
    print("%-26s %4g kt" % (case.name[:26], case.said["kt"]) + " " + "".join("%18s" % s for s in said))
print("%-34s" % "the worst" + "".join("%+18.3f" % worst[k] for k in LAWS))
print("the line at %.2f or better everywhere: %s" % (LINE, "yes" if not failed else "no, " + "; ".join(failed)))
