"""The heading hold's options in the linear model, for m7-strip-heading-hold.md, run H9.

The least stable lateral swing at each speed with each option's gains. Standard library only:
python3 111-heading-hold-options.py <the matrices>
"""
import os
import runpy
import sys

m = runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), "101-heading-hold-linear.py"))
OPTIONS = [
    ("today's", {}), ("heading 1.0", {"heading": 1.0}), ("heading 0.7", {"heading": 0.7}),
    ("bank 1.25", {"kp": 1.25}), ("roll rate 0.8", {"kd": 0.8}), ("yaw rate 1.2", {"yaw": 1.2}),
]
for case in m["read"](sys.argv[1]):
    if case.said["step"] != 1.0:
        continue
    print("%s, %g kt, flaps %g" % (case.name, case.said["kt"], case.said["flaps"]))
    for name, gains in OPTIONS:
        print("  %-14s %s" % (name, m["worst"](m["closed"](case, {**m["LAW"], **gains}))))
