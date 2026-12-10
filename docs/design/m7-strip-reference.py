"""Plain-Python reference numbers for m7-strip-profile.md (slice 2's profile and gates 2-4).

Not the strip evaluator and not a gate. It is a linear discrete lifting line (Phillips and Snyder,
J. Aircraft 37(4), 2000: horseshoes bound on the quarter chord, legs along the body x-axis,
control points at the bound midpoints) with equal-span strips. The note uses it for three
things: the profile's derived numbers, the expected discretization error that sets gates 2 and
4's tolerances, and the conditioning that sets gate 3's rounding bound. Standard library only;
`python3 -I docs/design/m7-strip-reference.py` prints every number the note quotes (a few
minutes, mostly the 64-strip solves).

Frame here: x aft, y right, z up, so the freestream at angle of attack a is (cos a, 0, sin a).
"""

import math

PI = math.pi
D = math.radians


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def mul(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def norm(a):
    return math.sqrt(dot(a, a))


UX = (1.0, 0.0, 0.0)


def horseshoe(p, a, b):
    """Velocity at p per unit circulation of the horseshoe inf -> a -> b -> inf, legs along +x."""
    r1, r2 = sub(p, a), sub(p, b)
    n1, n2 = norm(r1), norm(r2)
    v = (0.0, 0.0, 0.0)
    d = n2 * (n2 - dot(UX, r2))
    if d > 1e-12:
        v = add(v, mul(cross(UX, r2), 1.0 / d))
    d = n1 * (n1 - dot(UX, r1))
    if d > 1e-12:
        v = sub(v, mul(cross(UX, r1), 1.0 / d))
    c = cross(r1, r2)
    d = n1 * n2 * (n1 * n2 + dot(r1, r2))
    if norm(c) > 1e-12 * n1 * n2 and abs(d) > 1e-12:  # zero on the segment's own line
        v = add(v, mul(c, (n1 + n2) / d))
    return mul(v, 1.0 / (4 * PI))


def lu_solve(m, rhs):
    n = len(m)
    a = [row[:] + [rhs[i]] for i, row in enumerate(m)]
    for k in range(n):
        piv = max(range(k, n), key=lambda i: abs(a[i][k]))
        a[k], a[piv] = a[piv], a[k]
        for i in range(k + 1, n):
            f = a[i][k] / a[k][k]
            if f:
                row_i, row_k = a[i], a[k]
                for j in range(k, n + 1):
                    row_i[j] -= f * row_k[j]
    x = [0.0] * n
    for i in range(n - 1, -1, -1):
        x[i] = (a[i][n] - sum(a[i][j] * x[j] for j in range(i + 1, n))) / a[i][i]
    return x


def cond1(m):
    n = len(m)
    cols = [lu_solve(m, [1.0 if i == j else 0.0 for i in range(n)]) for j in range(n)]
    norm_m = max(sum(abs(m[i][j]) for i in range(n)) for j in range(n))
    return norm_m * max(sum(abs(c[i]) for i in range(n)) for c in cols)


class Strip:
    def __init__(self, a, b, chord, normal, alpha_geo, a0=2 * PI, al0=0.0, surface="wing"):
        self.a, self.b, self.c, self.n = a, b, chord, normal
        self.cp = mul(add(a, b), 0.5)
        self.span = norm(sub(b, a))
        self.alpha_geo, self.a0, self.al0, self.surface = alpha_geo, a0, al0, surface


def system(strips):
    infl = [[horseshoe(si.cp, sj.a, sj.b) for sj in strips] for si in strips]
    n = len(strips)
    m = [
        [(1.0 if i == j else 0.0) - 0.5 * strips[i].c * strips[i].a0 * dot(infl[i][j], strips[i].n) for j in range(n)]
        for i in range(n)
    ]
    return infl, m


def solve(strips, vinf):
    """Linear lifting line: Gamma_i = V c_i a0 (alpha_i - alpha_L0) / 2 with alpha_i including the
    induced normal velocity. Returns circulations and induced normal velocities."""
    infl, m = system(strips)
    V = norm(vinf)
    rhs = []
    for s in strips:
        ang = math.atan2(dot(vinf, s.n), dot(vinf, UX)) + s.alpha_geo
        rhs.append(0.5 * V * s.c * s.a0 * (ang - s.al0))
    g = lu_solve(m, rhs)
    w = [sum(dot(infl[i][j], strips[i].n) * g[j] for j in range(len(strips))) for i in range(len(strips))]
    return g, w


def coefficients(strips, vinf, sref, bref):
    """CL, CDi, roll and yaw coefficients (roll positive right wing down, yaw positive nose right)."""
    g, w = solve(strips, vinf)
    V = norm(vinf)
    q = 0.5 * V * V
    lift = sum(gi * s.span for gi, s in zip(g, strips)) * V
    di = -sum(gi * s.span * wi for gi, s, wi in zip(g, strips, w)) * V
    roll = -sum(gi * s.span * s.cp[1] for gi, s in zip(g, strips)) * V
    yaw = -sum(gi * s.span * wi * s.cp[1] for gi, s, wi in zip(g, strips, w)) * V
    return lift / (q * sref), di / (q * sref), roll / (q * sref * bref), yaw / (q * sref * bref)


def halves(n_half, semi, chord_at, alpha_at=lambda side, y0, y1: 0.0, dihedral=0.0, x=0.0, z0=0.0, a0=2 * PI, al0=0.0, surface="wing", y_root=0.0):
    """Equal-span strips over [y_root, semi] on each side, in left-tip-to-right-tip order."""
    out = []
    width = (semi - y_root) / n_half
    for side in (-1, 1):
        for k in range(n_half - 1, -1, -1) if side < 0 else range(n_half):
            y0, y1 = y_root + k * width, y_root + (k + 1) * width
            ya, yb = (-y1, -y0) if side < 0 else (y0, y1)
            za = z0 + (abs(ya) - y_root) * math.tan(dihedral)
            zb = z0 + (abs(yb) - y_root) * math.tan(dihedral)
            nrm = (0.0, -side * math.sin(dihedral), math.cos(dihedral))
            out.append(Strip((x, ya, za), (x, yb, zb), chord_at(0.5 * (y0 + y1)), nrm, alpha_at(side, y0, y1), a0, al0, surface))
    return out


def glauert_rectangular(ar, a0=2 * PI, terms=80):
    """Prandtl's lifting line for an untwisted rectangular wing by Glauert's Fourier series
    (odd terms, collocated at theta_k = k pi / (2 terms)): returns CL_alpha and 1/e."""
    mu = a0 / (4 * ar)
    ns = [2 * k + 1 for k in range(terms)]
    thetas = [(k + 1) * (PI / 2) / terms for k in range(terms)]
    m = [[math.sin(n * th) * (mu * n + math.sin(th)) for n in ns] for th in thetas]
    a = lu_solve(m, [mu * math.sin(th) for th in thetas])
    return PI * ar * a[0], sum(n * (an / a[0]) ** 2 for n, an in zip(ns, a))


def panel_stats(y0, y1, c0, c1, le0, le1, n=4000):
    """Area, MAC, MAC station and the MAC quarter chord's x for a linear panel (x forward)."""
    area = mac = yb = xq = 0.0
    for i in range(n):
        t = (i + 0.5) / n
        y, c, le, dy = y0 + t * (y1 - y0), c0 + t * (c1 - c0), le0 + t * (le1 - le0), (y1 - y0) / n
        area += c * dy
        mac += c * c * dy
        yb += c * y * dy
        xq += c * (le - 0.25 * c) * dy
    return area, mac / area, yb / area, xq / area


# The loft (assets-src/tools/extract-trainer-dims.ts), model space x forward, y up, z right.
W_ROOT_C, W_TIP_C, W_ROOT_LE, W_BREAK, W_SEMI, W_DIH = 1.62, 1.13, 0.86, 2.75, 5.5, D(1.5)
T_SPAN, T_ROOT_C, T_TIP_C, T_ROOT_LE, T_TIP_LE = (0.05, 1.72), 1.22, 0.72, -3.92, -4.16
F_SPAN, F_ROOT_C, F_TIP_C, F_ROOT_LE, F_TIP_LE = (0.3, 1.86), 1.52, 0.68, -3.32, -4.42
# The legacy definition (crates/vfs-sim/src/aircraft.rs), body FRD.
S_REF, B_REF, C_REF = 16.17, 11.0, 1.49
WING_POS, TAIL_POS, FIN_POS = (0.12, 2.65, -0.75), (-4.25, 0.0, 0.05), (-4.0, 0.0, -0.8)
TAIL_AREA, FIN_AREA = 3.6, 1.8
AL0_2412 = D(-2.0772)  # thin-airfoil value, printed below
TAU_026, TAU_038 = 0.6199, 0.7319


def glauert_tau(cf):
    th = math.acos(2 * cf - 1)
    return 1 - (th - math.sin(th)) / PI


def profile():
    print("== The profile's derived numbers (option A: loft shape, legacy placement) ==")
    area_in = W_BREAK * W_ROOT_C
    area_out = (W_SEMI - W_BREAK) * 0.5 * (W_ROOT_C + W_TIP_C)
    k = S_REF / (2 * (area_in + area_out))
    rc, tc = W_ROOT_C * k, W_TIP_C * k
    a_i = panel_stats(0.0, W_BREAK, rc, rc, 0.0, 0.0)
    a_o = panel_stats(W_BREAK, W_SEMI, rc, tc, 0.0, -0.25 * (rc - tc))
    half = a_i[0] + a_o[0]
    mac = (a_i[0] * a_i[1] + a_o[0] * a_o[1]) / half
    ybar = (a_i[0] * a_i[2] + a_o[0] * a_o[2]) / half
    print(f"wing: loft area {2 * (area_in + area_out):.4f} m2, chords x {k:.5f} -> root {rc:.4f}, tip {tc:.4f};"
          f" MAC {mac:.4f} (legacy chord {C_REF}); area centroid y {ybar:.4f}; AR {B_REF**2 / S_REF:.4f}")
    zr = WING_POS[2] + ybar * math.tan(W_DIH)
    print(f"  c/4 line x {WING_POS[0]:+.4f}; chord plane z root {zr:+.4f}, break {zr - W_BREAK * math.tan(W_DIH):+.4f},"
          f" tip {zr - W_SEMI * math.tan(W_DIH):+.4f}; LE x root {WING_POS[0] + 0.25 * rc:+.4f}, tip {WING_POS[0] + 0.25 * tc:+.4f}")
    # Horizontal tail, the loft's chord and LE laws carried to the centerline, scaled to 3.6 m2.
    sc = (T_TIP_C - T_ROOT_C) / (T_SPAN[1] - T_SPAN[0])
    sl = (T_TIP_LE - T_ROOT_LE) / (T_SPAN[1] - T_SPAN[0])
    c0, le0 = T_ROOT_C - T_SPAN[0] * sc, T_ROOT_LE - T_SPAN[0] * sl
    a = panel_stats(0.0, T_SPAN[1], c0, T_TIP_C, le0, T_TIP_LE)
    kt = TAIL_AREA / (2 * a[0])
    a = panel_stats(0.0, T_SPAN[1], c0 * kt, T_TIP_C * kt, le0, T_TIP_LE)
    dx = TAIL_POS[0] - a[3]
    print(f"h-tail: loft area to the centerline {2 * panel_stats(0.0, T_SPAN[1], c0, T_TIP_C, le0, T_TIP_LE)[0]:.4f}"
          f" (from 0.05 m: {2 * panel_stats(*T_SPAN, T_ROOT_C, T_TIP_C, T_ROOT_LE, T_TIP_LE)[0]:.4f}); chords x {kt:.5f} -> root {c0 * kt:.4f}, tip {T_TIP_C * kt:.4f};"
          f" MAC {a[1]:.4f} at y {a[2]:.4f}; AR {(2 * T_SPAN[1]) ** 2 / TAIL_AREA:.3f}")
    print(f"  LE x root {le0 + dx:+.4f}, tip {T_TIP_LE + dx:+.4f}; c/4 x root {le0 + dx - 0.25 * c0 * kt:+.4f},"
          f" tip {T_TIP_LE + dx - 0.25 * T_TIP_C * kt:+.4f}; LE sweep {math.degrees(math.atan(-sl)):.2f},"
          f" c/4 sweep {math.degrees(math.atan(-(sl - 0.25 * (T_TIP_C - T_ROOT_C) * kt / (T_SPAN[1] - T_SPAN[0])))):.2f}")
    # Fin, scaled to 1.8 m2, its MAC quarter chord on the legacy point.
    a = panel_stats(*F_SPAN, F_ROOT_C, F_TIP_C, F_ROOT_LE, F_TIP_LE)
    kf = FIN_AREA / a[0]
    a = panel_stats(*F_SPAN, F_ROOT_C * kf, F_TIP_C * kf, F_ROOT_LE, F_TIP_LE)
    dx, dh = FIN_POS[0] - a[3], -FIN_POS[2] - a[2]
    h = F_SPAN[1] - F_SPAN[0]
    print(f"fin: loft area {panel_stats(*F_SPAN, F_ROOT_C, F_TIP_C, F_ROOT_LE, F_TIP_LE)[0]:.4f}; chords x {kf:.5f} -> root {F_ROOT_C * kf:.4f},"
          f" tip {F_TIP_C * kf:.4f}; MAC {a[1]:.4f}; AR {h * h / FIN_AREA:.3f} (on a reflection plane {2 * h * h / FIN_AREA:.3f})")
    print(f"  root height {F_SPAN[0] + dh:.4f} (z {-(F_SPAN[0] + dh):+.4f}), tip height {F_SPAN[1] + dh:.4f} (z {-(F_SPAN[1] + dh):+.4f});"
          f" LE x root {F_ROOT_LE + dx:+.4f}, tip {F_TIP_LE + dx:+.4f}; LE sweep {math.degrees(math.atan((F_ROOT_LE - F_TIP_LE) / h)):.2f},"
          f" c/4 sweep {math.degrees(math.atan(((F_ROOT_LE - 0.25 * F_ROOT_C * kf) - (F_TIP_LE - 0.25 * F_TIP_C * kf)) / h)):.2f}")
    l_t, l_v = WING_POS[0] - TAIL_POS[0], WING_POS[0] - FIN_POS[0]
    print(f"arms from the wing's c/4: tail {l_t:.3f} m, fin {l_v:.3f} m; V_H {TAIL_AREA * l_t / (S_REF * mac):.3f}, V_V {FIN_AREA * l_v / (S_REF * B_REF):.4f}")
    for name, cf in (("flaps and ailerons", 1 - 0.74), ("elevator", 1 - 0.62), ("rudder", 1 - 0.72)):
        print(f"Glauert tau, {name} (cf/c {cf:.2f}): {glauert_tau(cf):.4f}")
    m, p = 0.02, 0.4
    n = 200000
    a0 = a1 = a2 = 0.0
    for i in range(n):
        th = (i + 0.5) / n * PI
        x = 0.5 * (1 - math.cos(th))
        dz = (2 * m / p**2 * (p - x) if x < p else 2 * m / (1 - p) ** 2 * (p - x)) * PI / n
        a0 += dz * (math.cos(th) - 1)
        a1 += dz * math.cos(th)
        a2 += dz * math.cos(2 * th)
    print(f"thin-airfoil NACA 2412: zero-lift angle {-math.degrees(a0 / PI):.4f} deg, cm_c/4 {PI / 4 * (2 / PI) * (a2 - a1):.5f}")
    w = 2550 * 0.45359237 * 9.80665
    for lab, kt_ in (("flaps up", 53), ("flaps 10", 50), ("flaps 30", 48)):
        v = kt_ * 0.514444
        print(f"handbook stall {lab} {kt_} KCAS at 2550 lb: CL_max {2 * w / (1.225 * v * v * S_REF):.3f}")
    for v in (25, 30, 45, 60):
        print(f"Reynolds at {v} m/s (nu 1.46e-5): wing MAC {v * mac / 1.46e-5 / 1e6:.2f} M, tail MAC {v * 1.0707 / 1.46e-5 / 1e6:.2f} M")
    return rc, tc


def trainer(n_half, rc, tc, ail=0.0, flap=0.0, tail_half=0, elev=0.0, placement="A"):
    def chord(y):
        return rc if y <= W_BREAK else rc + (tc - rc) * (y - W_BREAK) / (W_SEMI - W_BREAK)

    def covered(y0, y1, lo, hi):
        return max(0.0, min(y1, hi) - max(y0, lo)) / (y1 - y0)

    def wing_alpha(side, y0, y1):
        return D(2.0) + TAU_026 * (side * ail * covered(y0, y1, 3.05, 5.1) + flap * covered(y0, y1, 0.62, 2.75))

    st = halves(n_half, W_SEMI, chord, wing_alpha, W_DIH, al0=AL0_2412)
    if tail_half:
        if placement == "A":
            # The wing's root chord plane passes 2.60 m inboard of the legacy point (its area centroid).
            z_root = WING_POS[2] + 2.6 * math.tan(W_DIH)
            tr, tt, dx, dz, y_root = 1.3222, 0.7708, WING_POS[0] - TAIL_POS[0], -(TAIL_POS[2] - z_root), 0.0
        else:
            tr, tt, dx, dz, y_root = T_ROOT_C, T_TIP_C, 0.455 + 4.2776, -0.86, 0.05

        def tchord(y):
            return tr + (tt - tr) * (y - y_root) / (T_SPAN[1] - y_root)

        st += halves(tail_half, T_SPAN[1], tchord, lambda side, y0, y1: D(-1.5) + TAU_038 * elev, 0.0, dx, dz, surface="tail", y_root=y_root)
    return st


def vel(alpha, beta):
    return (math.cos(alpha) * math.cos(beta), -math.sin(beta), math.sin(alpha) * math.cos(beta))


def placement(rc, tc):
    print("== Placement: wing and tail neutral point (a0 = 2 pi, no fuselage, no propwash) ==")
    for name, args, x_cg, mac in (
        ("A legacy placement", dict(rc=rc, tc=tc, placement="A"), WING_POS[0] - 0.0, 1.4864),
        ("B the loft as drawn", dict(rc=W_ROOT_C, tc=W_TIP_C, placement="B"), 0.455, 1.5142),
    ):
        st = trainer(16, tail_half=8, **args)
        for s in st:  # lift proportional to alpha, so its centroid is the neutral point
            s.alpha_geo, s.al0 = 0.0, 0.0
        g, _ = solve(st, vel(D(1.0), 0.0))
        lift = [gi * s.span for gi, s in zip(g, st)]
        x_np = sum(l_ * s.cp[0] for l_, s in zip(lift, st)) / sum(lift)
        print(f"{name}: neutral point {x_np:.3f} m aft of the wing's c/4, CG {x_cg:.3f} m aft -> margin {100 * (x_np - x_cg) / mac:+.1f}% MAC")


def gate2():
    print("== Gate 2's reference: errors of equal-span strips against theory ==")
    alpha = D(1.0)
    vinf = vel(alpha, 0.0)
    for ar in (4.0, 7.483, 10.0):
        c0 = 4 * B_REF / (PI * ar)
        res = {}
        for n in (12, 16, 32, 64):
            st = halves(n, B_REF / 2, lambda y: c0 * math.sqrt(max(0.0, 1 - (2 * y / B_REF) ** 2)))
            sref = sum(s.c * s.span for s in st)
            ar_d = B_REF**2 / sref
            cl, cdi, _, _ = coefficients(st, vinf, sref, B_REF)
            res[n] = (cl / alpha / (2 * PI / (1 + 2 / ar_d)) - 1, cdi * PI * ar_d / cl**2 - 1)
        ext = tuple(2 * res[64][i] - res[32][i] for i in range(2))
        print(f"elliptic AR {ar}: " + "  ".join(f"N{n} CLa {100 * e[0]:+.3f}% 1/e {100 * e[1]:+.3f}%" for n, e in res.items())
              + f"  extrapolated CLa {100 * ext[0]:+.3f}% 1/e {100 * ext[1]:+.3f}%")
    for ar in (6.0, 7.483):
        cla, inv_e = glauert_rectangular(ar)
        cla2, inv_e2 = glauert_rectangular(ar, terms=160)
        c = B_REF / ar
        res = {}
        for n in (12, 16, 32, 64):
            cl, cdi, _, _ = coefficients(halves(n, B_REF / 2, lambda y: c), vinf, B_REF * c, B_REF)
            res[n] = (cl / alpha / cla - 1, cdi * PI * ar / cl**2 / inv_e - 1)
        ext = tuple(2 * res[64][i] - res[32][i] for i in range(2))
        print(f"rectangular AR {ar}: Glauert CLa {cla:.5f}/rad 1/e {inv_e:.5f} (160 terms {cla2:.5f}, {inv_e2:.5f});"
              f" tau {(2 * PI / cla - 1) * ar / 2 - 1:.4f} delta {inv_e - 1:.4f}")
        print("   " + "  ".join(f"N{n} CLa {100 * e[0]:+.3f}% 1/e {100 * e[1]:+.3f}%" for n, e in res.items())
              + f"  extrapolated CLa {100 * ext[0]:+.3f}% 1/e {100 * ext[1]:+.3f}%")


def gate4(rc, tc):
    print("== Gate 4's reference: the trainer's planform, 16 against 32 (and 12, 64) ==")
    cases = (
        ("alpha 4", dict(), vel(D(4), 0.0)),
        ("alpha 4, beta 10", dict(), vel(D(4), D(10))),
        ("alpha 4, aileron 10", dict(ail=D(10)), vel(D(4), 0.0)),
        ("alpha 4, flaps 30 (linear)", dict(flap=D(30)), vel(D(4), 0.0)),
        ("alpha 10, wing and tail", dict(tail_half=1), vel(D(10), 0.0)),
        ("alpha 4, tail, elevator -10", dict(tail_half=1, elev=D(-10)), vel(D(4), 0.0)),
    )
    for name, kw, v in cases:
        rows = {}
        for n in (12, 16, 32, 64):
            kw2 = dict(kw)
            if kw2.get("tail_half"):
                kw2["tail_half"] = n // 2
            rows[n] = coefficients(trainer(n, rc, tc, **kw2), v, S_REF, B_REF)
        parts = []
        for i, lab in enumerate(("CL", "CDi", "Cl", "Cn")):
            if abs(rows[32][i]) > 1e-9:
                parts.append(f"{lab} 16/32 {100 * (rows[16][i] / rows[32][i] - 1):+.2f}% 12/32 {100 * (rows[12][i] / rows[32][i] - 1):+.2f}% 16/64 {100 * (rows[16][i] / rows[64][i] - 1):+.2f}%")
        print(f"{name}: " + "; ".join(parts))
    for n, t in ((16, 8), (32, 16)):
        _, m = system(trainer(n, rc, tc, tail_half=t))
        print(f"cond1 of the linear system, wing {n}/half and tail {t}/half ({len(m)} strips): {cond1(m):.2f}")


def loading(rc, tc):
    print("== Spanwise loading, untwisted, alpha 8 deg: local cl over its peak, right half ==")
    for flap in (0.0, D(30)):
        st = trainer(16, rc, tc, flap=flap)
        g, _ = solve(st, vel(D(8), 0.0))
        right = [(s.cp[1], 2 * gi / s.c) for s, gi in zip(st, g) if s.cp[1] > 0]
        peak = max(c for _, c in right)
        print(f"flaps {math.degrees(flap):.0f}: " + " ".join(f"{y:.2f}:{c / peak:.3f}" for y, c in right))
    up = coefficients(trainer(16, rc, tc), vel(D(4), 0.0), S_REF, B_REF)[0]
    down = coefficients(trainer(16, rc, tc, flap=D(30)), vel(D(4), 0.0), S_REF, B_REF)[0]
    print(f"linear Glauert flaps 30 at alpha 4: CL {up:.4f} -> {down:.4f}, increment {down - up:.4f};"
          f" legacy full flap at fixed alpha: {0.4 + 4.65 * 0.12 * D(30):.4f}")


if __name__ == "__main__":
    rc, tc = profile()
    placement(rc, tc)
    loading(rc, tc)
    gate2()
    gate4(rc, tc)
