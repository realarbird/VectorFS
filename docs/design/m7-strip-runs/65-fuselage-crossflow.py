"""A fuselage's crossflow force by stations: NASA TR R-29's rounded rectangle, 1.5 deep to 1 wide.

Each station meets the air's velocity across the body, V_n, at the angle phi from the body's depth
axis. Its force is 0.5 rho V_n^2 times (X * width along the depth, L * depth across), both along
the flow. Coefficients read by eye from figures 6 and 7; phi over 45 deg is figure 7's shape,
turned on its side. The two figures share 45 deg.
"""
import math

DEG = math.pi / 180
# phi: (X on the width, L on the depth), at the lowest Reynolds number tested, about 0.2e6.
LOW = {0: (.47, 0), 5: (.80, -.34 / 1.5), 10: (.88, -.27 / 1.5), 15: (1.13, .30 / 1.5), 35: (1.38, 1.54 / 1.5),
       45: (1.26, 1.45), 55: (.57 * 1.5, 1.65), 75: (-.28 * 1.5, 1.27), 80: (-.39 * 1.5, 1.30),
       85: (-.20 * 1.5, 1.27), 90: (0, 1.38)}
# And at 1.0e6 (figure 7's at its highest, 1.4e6 on the depth).
HIGH = {0: (.42, 0), 5: (.34, .79 / 1.5), 10: (.14, 1.54 / 1.5), 15: (.03, 1.83 / 1.5), 35: (.23, 1.58 / 1.5),
        45: (.28, .655), 55: (.43 * 1.5, .68), 75: (.77 * 1.5, .42), 80: (.55 * 1.5, .51),
        85: (.30 * 1.5, .60), 90: (0, .68)}


def section(table, phi):
    k = sorted(table)
    for a, b in zip(k, k[1:]):
        if phi <= b:
            t = (phi - a) / (b - a)
            return tuple(p + t * (q - p) for p, q in zip(table[a], table[b]))
    return table[90]


def between(rows, x):
    for a, b in zip(rows, rows[1:]):
        if a[0] <= x <= b[0]:
            t = (x - a[0]) / (b[0] - a[0])
            return [p + t * (q - p) for p, q in zip(a[1:], b[1:])]
    return None


def body(table, stations, cg, area, span, chord, alpha, rate, n=400):
    """C_n, C_Y, C_N, C_m of a body turning about the wind through its CG, clockwise from above.

    stations: x aft of the nose, top z, bottom z (up positive, from the CG's line), width; meters.
    V = 1. Body axes: x forward, y right, z down."""
    p, r = rate * 2 / span * math.cos(alpha), rate * 2 / span * math.sin(alpha)
    x0, x1 = stations[0][0], stations[-1][0]
    d = (x1 - x0) / n
    out = [0.0] * 4
    for i in range(n):
        s = x0 + (i + .5) * d
        top, bottom, width = between(stations, s)
        depth, z, x = top - bottom, -0.5 * (top + bottom), cg - s
        # The body point's own velocity through the air.
        v, w = r * x - p * z, math.sin(alpha)
        vn = math.hypot(v, w)
        phi = math.atan2(abs(v), abs(w)) / DEG
        X, L = section(table, phi)
        y_force = -math.copysign(1, v) * L * depth * vn * vn * d
        z_force = -math.copysign(1, w) * X * width * vn * vn * d
        out[0] += x * y_force / (area * span)
        out[1] += y_force / area
        out[2] -= z_force / area
        out[3] -= x * z_force / (area * chord)
    return out


# CR-3246's model D with the long body, from its figures 3 and 5, cm: aft of the nose, top, bottom
# (from the reference line, on which the CG is to 0.4 cm), width.
S5 = 142.5 / 880
side = [(347, 754, 754.5), (386, 735, 770), (420, 727, 801), (460, 720, 806), (510, 715, 809), (525, 713, 804),
        (560, 692, 804), (600, 672, 804), (640, 667, 803), (700, 668, 803), (770, 677, 801), (850, 686, 794),
        (900, 692, 788), (1000, 703, 773), (1100, 712, 760), (1155, 718, 751)]
plan = [(0, .1), (6.0, 5.0), (7.8, 13.7), (34.6, 18.6), (67.2, 18.2), (133.7, 3.0)]
MODEL_D = [((x - 347) * S5 / 100, (752 - t) * S5 / 100, (752 - b) * S5 / 100,
            between(plan, (x - 347) * S5)[0] / 100) for x, t, b in side]
D = dict(stations=MODEL_D, cg=.474, area=.448, span=1.8, chord=.245)

# Ours: assets-src's dims.json (x forward of the datum, top, bottom, half width), m, the wing's
# area, span and chord from aircraft.rs. The CG is taken at the datum.
loft = [(2.17, .1, -.15, .17), (2.08, .28, -.29, .38), (1.82, .41, -.4, .5), (1.25, .53, -.44, .55),
        (1.02, .6, -.45, .56), (.72, .85, -.46, .57), (.38, 1.04, -.46, .575), (-.3, 1.07, -.46, .57),
        (-.9, 1.04, -.42, .54), (-1.6, .86, -.32, .44), (-2.6, .62, -.14, .3), (-3.6, .44, .02, .18),
        (-4.6, .3, .12, .075), (-4.98, .26, .16, .02)]
OURS = dict(stations=[(2.17 - x, t, b, 2 * h) for x, t, b, h in loft], cg=2.17, area=16.17, span=11.0, chord=1.49)

RATES = [.1, .2, .3, .4, .5, .6, .7, .8, .9]
if __name__ == '__main__':
    for name, who, tables in [('NASA model D, body alone', D, [('low', LOW), ('high', HIGH)]),
                              ('Our fuselage', OURS, [('high', HIGH), ('low', LOW)])]:
        area = sum((b[0] - a[0]) * ((a[1] - a[2]) + (b[1] - b[2])) / 2 for a, b in zip(who['stations'], who['stations'][1:]))
        print(f"\n{name}: side area {area:.4f} m2, {area / who['area']:.3f} of the wing's")
        for label, table in tables:
            print(f'  R-29 at the {label} Reynolds number. C_n against Omega b/2V:')
            print('   alpha ' + ' '.join(f'{r:8.1f}' for r in RATES))
            for a in (30, 40, 50, 60, 70, 80, 90):
                print(f'   {a:4d}  ' + ' '.join(f"{body(table, alpha=a * DEG, rate=r, **who)[0]:+8.4f}" for r in RATES))
            still = [body(table, alpha=a * DEG, rate=0.0, **who) for a in (30, 50, 70, 90)]
            print('   not turning, alpha 30, 50, 70, 90: C_N ' + ' '.join(f'{s[2]:.3f}' for s in still)
                  + '; C_m ' + ' '.join(f'{s[3]:+.3f}' for s in still))
