"""Gate HH6 (m7-strip-heading-hold.md): with the strips' bank gain, 1.25, every lateral swing of the
closed loop dies away by at least 0.1 per second, at 55 to 90 kt, at sea level and 8,000 ft.

Reads what heading_hold.rs's hh6_the_linear_model_s_matrices prints. A swing's period is 0.3 to 60 s,
as in 101-heading-hold-linear.py. Standard library only: python3 -I 119-hh6.py <the matrices>
"""
import os
import runpy
import sys

m = runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), "101-heading-hold-linear.py"))
cases = m["read"](sys.argv[1])
failed = 0
for case in cases:
    rows = []
    for gain in (1.25, 2.5):
        swings = [x for x in m["modes"](m["closed"](case, {**m["LAW"], "kp": gain})) if x[2] > 0.5]
        rows.append("; ".join("%+.4f/s, %.2f s" % x[:2] for x in swings) or "no swing")
        if gain == 1.25 and any(x[0] > -0.1 for x in swings):
            failed += 1
            rows[0] += " FAILS"
    print("HH6 %s %g kt: %s | with today's gain: %s" % (case.name, case.said["kt"], *rows))
print("HH6: %d cases, %d fail" % (len(cases), failed))
sys.exit(1 if failed or len(cases) != 16 else 0)
