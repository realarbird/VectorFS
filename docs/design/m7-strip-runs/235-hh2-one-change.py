"""The least steady swing at HH2's two failing points, for each arm of run 234 (m7-strip-heading-hold.md,
"HH2's two failures, one change at a time"): with the heading held at the strips' gain, 1.25, and with nobody
flying. Reads run 234's matrices. Standard library only: python3 -I 235-hh2-one-change.py
"""
import os
import runpy

HERE = os.path.dirname(os.path.abspath(__file__))
m = runpy.run_path(os.path.join(HERE, "101-heading-hold-linear.py"))
nobody = {k: 0.0 for k in m["LAW"]}

for case in m["read"](os.path.join(HERE, "234-hh2-one-change.txt")):
    said = []
    for law in ({**m["LAW"], "kp": 1.25}, nobody):
        found = [x for x in m["modes"](m["closed"](case, law)) if x[2] > 0.5 and 1.5 < x[1] < 12]
        said.append("%+.3f/s, %.2f s" % max(found)[:2] if found else "no swing")
    print("%s, alpha %.2f: the heading held %s | nobody flying %s" % (case.name, case.said["alpha"], *said))
