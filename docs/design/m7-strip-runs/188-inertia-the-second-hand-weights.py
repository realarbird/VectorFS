# The lead's check on run 182, added after its result (m7-inertia-from-weights-and-arms.md): the body's, the
# tail's and the engine's weights, each alone at either end of its band. Does either set's fit change?
# The band is worked out again about the moved middle, with that one item's own band left out.
import contextlib, io, runpy, sys
from math import sqrt
with contextlib.redirect_stdout(io.StringIO()):
    g = runpy.run_path(sys.argv[1])
MIDDLE, BANDS, load = g['MIDDLE'], g['BANDS'], g['load']
SETS = (("the maker's", g['MAKER']), ('the other', g['OTHER']))
def band(name, middle, skip):
    mid = load(name, middle)[3]
    down, up = [0.] * 3, [0.] * 3
    for k, b in BANDS.items():
        if k == skip: continue
        for a in range(3):
            d = [load(name, {**middle, k: e})[3][a] - mid[a] for e in b] + [0.]
            down[a] += min(d) ** 2; up[a] += max(d) ** 2
    return mid, [(m - sqrt(x), m + sqrt(y)) for m, x, y in zip(mid, down, up)]
for what in (None, 'shell', 'tail', 'engine'):
    for end in ((None,) if what is None else BANDS[what]):
        middle = MIDDLE if what is None else {**MIDDLE, what: end}
        rest = g['empty'](middle)[2]
        print('as run 182' if what is None else f"\n{what} at {end} kg", f"(the rest at {rest:.2f} m)")
        for name in ('L1', 'L2', 'L3'):
            mid, b = band(name, middle, what)
            told = []
            for who, v in SETS:
                out = [f"{axis} by {lo - x if x < lo else x - hi:.0f}" for axis, x, (lo, hi) in zip(('roll', 'pitch', 'yaw'), v, b) if not lo <= x <= hi]
                told.append(f"{who} {'FITS' if not out else 'out on ' + ', '.join(out)}")
            print(f"  {name}: roll {b[0][0]:.0f} to {b[0][1]:.0f}, pitch {b[1][0]:.0f} to {b[1][1]:.0f}, yaw {b[2][0]:.0f} to {b[2][1]:.0f}; {'; '.join(told)}")
