"""How fast the nose swings, before and after the second profile revision: prediction 5's first half
(m7-strip-profile-revision-2.md). Reads the matrices of run 134 (before) and run 219 (after), with the
controls held and with the heading hold's half gain. The swing is the least damped one of 1.5 to 12 s.
Standard library only: python3 -I 222-nose-swing.py
"""
import os
import runpy

HERE = os.path.dirname(os.path.abspath(__file__))
m = runpy.run_path(os.path.join(HERE, "101-heading-hold-linear.py"))


def swings(name, law):
    out = {}
    for case in m["read"](os.path.join(HERE, name)):
        found = [x for x in m["modes"](m["closed"](case, law)) if x[2] > 0.5 and 1.5 < x[1] < 12]
        out[case.name, case.said["kt"]] = max(found, key=lambda x: x[0])
    return out


for title, law in (
    ("the controls held", {k: 0.0 for k in m["LAW"]}),
    ("the heading hold, half gain", {**m["LAW"], "kp": 1.25}),
):
    before, after = swings("134-step7a-hh6.txt", law), swings("219-revision-2-hh6.txt", law)
    print(title)
    for key, (grows, period, *_) in before.items():
        now = after[key]
        print("  %s %g kt: %.2f s to %.2f s, %.1f%% slower; %+.3f to %+.3f per second"
              % (*key, period, now[1], 100 * (1 - period / now[1]), grows, now[0]))
