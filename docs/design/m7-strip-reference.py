"""Plain-Python reference numbers for m7-strip-profile.md (slice 2's profile and gates 2-4).

Not the strip evaluator and not a gate. It is a linear discrete lifting line built the way the
approved design (m7-strip-aerodynamics.md) builds the evaluator, with the profile note's
proposals:

- horseshoes with legs along the body x-axis (Phillips and Snyder, J. Aircraft 37(4), 2000),
  each surface's bound vortices in the plane normal to x through its MAC quarter chord (the
  note's "bound lines"), the induced velocity taken at each bound segment's midpoint;
- each strip's section and force at its true quarter chord at mid-span, its angle and speed from
  the velocity normal to that quarter chord (the approved "spanwise component is dropped");
- the wing solved alone, the tail and fin fed by the wing's wake one way and at steady state
  (the approved lag states settled); the fin's root on a reflection plane; the wing's trailing
  legs inside the fuselage band weighted out of the fin's sidewash; DATCOM's sidewash factor on
  the fin's sideslip; DATCOM's wing-height increment to the dihedral effect as a body rolling
  moment;
- linear sections (a0 = 2 pi, stated zero-lift angles), no profile drag, no section moment.

The note uses it for the profile's derived numbers, the expected discretization error that
sets gates 2 and 4's tolerances, the conditioning that sets gate 3's rounding bound, the
fin's evidence, and the dihedral effect against the legacy's. Standard library only;
`python3 -I docs/design/m7-strip-reference.py` prints every number the note quotes, in about
five seconds, except the lead's probe of the fin's sidewash, which the note reproduces with the
previous version (wing and tail solved together).

Frames: the solver works in a reference frame with x aft from the wing's quarter chord, y
right and z up from the wing's root chord plane. The profile's numbers are in body FRD (x
forward, y right, z down), origin at the body datum.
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


def unit(a):
    return mul(a, 1.0 / norm(a))


UX = (1.0, 0.0, 0.0)


def leg(p, q):
    """Velocity at p per unit circulation of the semi-infinite vortex from q to +inf along +x."""
    r = sub(p, q)
    n = norm(r)
    d = n * (n - dot(UX, r))
    return mul(cross(UX, r), 1.0 / (4 * PI * d)) if d > 1e-12 else (0.0, 0.0, 0.0)


def bound(p, a, b):
    """Velocity at p per unit circulation of the segment a -> b (zero on its own line)."""
    r1, r2 = sub(p, a), sub(p, b)
    n1, n2 = norm(r1), norm(r2)
    c = cross(r1, r2)
    d = n1 * n2 * (n1 * n2 + dot(r1, r2))
    if norm(c) > 1e-12 * n1 * n2 and abs(d) > 1e-12:
        return mul(c, (n1 + n2) / (d * 4 * PI))
    return (0.0, 0.0, 0.0)


def horseshoe(p, a, b, weight=None):
    """The horseshoe inf -> a -> b -> inf, legs along +x. `weight(point)` scales each trailing leg."""
    v = bound(p, a, b)
    wb = 1.0 if weight is None else weight(b)
    wa = 1.0 if weight is None else weight(a)
    if wb:
        v = add(v, mul(leg(p, b), wb))
    if wa:
        v = sub(v, mul(leg(p, a), wa))
    return v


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
    """a, b: the bound segment (on the surface's bound line); ref: the true quarter chord at mid-span,
    where the onset, the section and the force are taken; span_dir: the true quarter-chord direction."""

    def __init__(self, a, b, ref, span_dir, normal, chord, alpha_geo=0.0, a0=2 * PI, al0=0.0, images=(), surface="wing"):
        self.a, self.b, self.ref, self.n, self.c = a, b, ref, normal, chord
        self.cp = mul(add(a, b), 0.5)
        self.l = sub(b, a)
        self.s = unit(span_dir)
        self.ch = unit(sub(UX, mul(self.s, dot(UX, self.s))))
        self.alpha_geo, self.a0, self.al0, self.images = alpha_geo, a0, al0, images
        side = "L" if ref[1] < -1e-12 else "R" if ref[1] > 1e-12 else ""
        self.surface = surface + (" " + side if side else "")


def influence(strips, points, weight=None):
    """Velocity at each point per unit circulation of each strip, its images included."""
    out = []
    for p in points:
        row = []
        for s in strips:
            v = horseshoe(p, s.a, s.b, weight)
            for ia, ib in s.images:
                v = add(v, horseshoe(p, ia, ib, weight))
            row.append(v)
        out.append(row)
    return out


def system(strips, onsets):
    """Gamma_i = (1/2) c_i |Vs|^2 cl / |V x l^| with cl = a0 (alpha_n + w.n / |Vs| - alpha_L0), where Vs is
    the onset normal to the strip's true quarter chord and alpha_n its angle in that plane."""
    n = len(strips)
    infl = influence(strips, [s.cp for s in strips])
    m, rhs = [], []
    for i, s in enumerate(strips):
        v = onsets[i]
        vs = norm(sub(v, mul(s.s, dot(v, s.s))))
        k = 0.5 * s.c * s.a0 * vs / norm(cross(v, unit(s.l)))
        m.append([(1.0 if i == j else 0.0) - k * dot(infl[i][j], s.n) for j in range(n)])
        rhs.append(k * vs * (math.atan2(dot(v, s.n), dot(v, s.ch)) + s.alpha_geo - s.al0))
    return infl, m, rhs


def solve(strips, onsets):
    infl, m, rhs = system(strips, onsets)
    g = lu_solve(m, rhs)
    w = [tuple(sum(infl[i][j][k] * g[j] for j in range(len(strips))) for k in range(3)) for i in range(len(strips))]
    return g, w


def induced_at(strips, g, points, weight=None):
    infl = influence(strips, points, weight)
    return [tuple(sum(row[j][k] * g[j] for j in range(len(strips))) for k in range(3)) for row in infl]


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


def glauert_rectangular(ar, a0=2 * PI, terms=80):
    """Prandtl's lifting line for an untwisted rectangular wing by Glauert's Fourier series
    (odd terms, collocated at theta_k = k pi / (2 terms)): returns CL_alpha and 1/e."""
    mu = a0 / (4 * ar)
    ns = [2 * k + 1 for k in range(terms)]
    thetas = [(k + 1) * (PI / 2) / terms for k in range(terms)]
    m = [[math.sin(n * th) * (mu * n + math.sin(th)) for n in ns] for th in thetas]
    a = lu_solve(m, [mu * math.sin(th) for th in thetas])
    return PI * ar * a[0], sum(n * (an / a[0]) ** 2 for n, an in zip(ns, a))


def glauert_tau(cf):
    th = math.acos(2 * cf - 1)
    return 1 - (th - math.sin(th)) / PI


# The loft (assets-src/tools/extract-trainer-dims.ts), model space x forward, y up, z right.
W_ROOT_C, W_TIP_C, W_ROOT_LE, W_BREAK, W_SEMI, W_DIH, W_TOP = 1.62, 1.13, 0.86, 2.75, 5.5, D(1.5), 1.06
T_SPAN, T_ROOT_C, T_TIP_C, T_ROOT_LE, T_TIP_LE, T_PLANE = (0.05, 1.72), 1.22, 0.72, -3.92, -4.16, 0.2
F_SPAN, F_ROOT_C, F_TIP_C, F_ROOT_LE, F_TIP_LE = (0.3, 1.86), 1.52, 0.68, -3.32, -4.42
# fuselageStations: x, top y, bottom y, half-width.
FUSELAGE = ((2.17, 0.1, -0.15, 0.17), (2.08, 0.28, -0.29, 0.38), (1.82, 0.41, -0.4, 0.5), (1.25, 0.53, -0.44, 0.55),
            (1.02, 0.6, -0.45, 0.56), (0.72, 0.85, -0.46, 0.57), (0.38, 1.04, -0.46, 0.575), (-0.3, 1.07, -0.46, 0.57),
            (-0.9, 1.04, -0.42, 0.54), (-1.6, 0.86, -0.32, 0.44), (-2.6, 0.62, -0.14, 0.3), (-3.6, 0.44, 0.02, 0.18),
            (-4.6, 0.3, 0.12, 0.075), (-4.98, 0.26, 0.16, 0.02))
FUSELAGE_SIDE = 0.5  # the loft's wing rootSpan: where its wing meets the fuselage
# The legacy definition (crates/vfs-sim/src/aircraft.rs), body FRD.
S_REF, B_REF, C_REF = 16.17, 11.0, 1.49
WING_POS, TAIL_POS, FIN_POS = (0.12, 2.65, -0.75), (-4.25, 0.0, 0.05), (-4.0, 0.0, -0.8)
TAIL_AREA, FIN_AREA = 3.6, 1.8
AL0_2412 = D(-2.0772)  # thin-airfoil value, printed below
TAU_026, TAU_038, TAU_028 = glauert_tau(0.26), glauert_tau(0.38), glauert_tau(0.28)


def profile():
    """Prints the profile's derived numbers and returns option A's geometry (body FRD)."""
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
    tail_geo = dict(y0=0.0, y1=T_SPAN[1], c0=c0 * kt, c1=T_TIP_C * kt, le0=le0 + dx, le1=T_TIP_LE + dx, z=TAIL_POS[2], x_line=TAIL_POS[0])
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
    fin_geo = dict(h0=F_SPAN[0] + dh, h1=F_SPAN[1] + dh, c0=F_ROOT_C * kf, c1=F_TIP_C * kf, le0=F_ROOT_LE + dx, le1=F_TIP_LE + dx, x_line=FIN_POS[0])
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
    return dict(rc=rc, tc=tc, mac=mac, tail=tail_geo, fin=fin_geo, frame=(WING_POS[0], zr))


def loft_geometry():
    """Option B, the loft as drawn: the same builders on the loft's own wing, tail and frame."""
    a = panel_stats(*T_SPAN, T_ROOT_C, T_TIP_C, T_ROOT_LE, T_TIP_LE)
    tail_geo = dict(y0=T_SPAN[0], y1=T_SPAN[1], c0=T_ROOT_C, c1=T_TIP_C, le0=T_ROOT_LE, le1=T_TIP_LE, z=-T_PLANE, x_line=a[3])
    a_i = panel_stats(0.0, W_BREAK, W_ROOT_C, W_ROOT_C, 0.0, 0.0)
    a_o = panel_stats(W_BREAK, W_SEMI, W_ROOT_C, W_TIP_C, 0.0, -0.25 * (W_ROOT_C - W_TIP_C))
    mac = (a_i[0] * a_i[1] + a_o[0] * a_o[1]) / (a_i[0] + a_o[0])
    return dict(rc=W_ROOT_C, tc=W_TIP_C, mac=mac, tail=tail_geo, frame=(W_ROOT_LE - 0.25 * W_ROOT_C, -W_TOP))


def to_ref(frame, x, y, z):
    """Body FRD -> the reference frame (x aft from the wing's c/4, z up from its root chord plane)."""
    return (frame[0] - x, y, -(z - frame[1]))


def onset(p, vinf, rates, datum):
    """The air velocity at p: the freestream less the body's rotation (p, q, r in body FRD)."""
    w = (-rates[0], rates[1], -rates[2])
    return sub(vinf, cross(w, sub(p, datum)))


def vel(alpha, beta):
    return (math.cos(alpha) * math.cos(beta), -math.sin(beta), math.sin(alpha) * math.cos(beta))


def wing(n_half, rc, tc, ail=0.0, flap=0.0, linear=False):
    """The wing halves, root at the centerline, quarter chord unswept on x = 0, 1.5 deg dihedral."""

    def chord(y):
        return rc if y <= W_BREAK else rc + (tc - rc) * (y - W_BREAK) / (W_SEMI - W_BREAK)

    def covered(y0, y1, lo, hi):
        return max(0.0, min(y1, hi) - max(y0, lo)) / (y1 - y0)

    out, width, t = [], W_SEMI / n_half, math.tan(W_DIH)
    for side in (-1, 1):
        for k in range(n_half - 1, -1, -1) if side < 0 else range(n_half):
            y0, y1 = k * width, (k + 1) * width
            ya, yb = (-y1, -y0) if side < 0 else (y0, y1)
            a, b = (0.0, ya, abs(ya) * t), (0.0, yb, abs(yb) * t)
            alpha = 0.0 if linear else D(2.0) + TAU_026 * (side * ail * covered(y0, y1, 3.05, 5.1) + flap * covered(y0, y1, 0.62, 2.75))
            nrm = (0.0, -side * math.sin(W_DIH), math.cos(W_DIH))
            out.append(Strip(a, b, mul(add(a, b), 0.5), sub(b, a), nrm, chord(0.5 * (y0 + y1)), alpha, al0=0.0 if linear else AL0_2412))
    return out


def tail(n_half, g, frame, elev=0.0, swept=False, linear=False):
    """The half-tails, bound on the straight line through the MAC quarter chord (x_line) or on the swept quarter chord."""
    span = g["y1"] - g["y0"]

    def c4(y):
        t = (y - g["y0"]) / span
        return g["le0"] + t * (g["le1"] - g["le0"]) - 0.25 * (g["c0"] + t * (g["c1"] - g["c0"]))

    out = []
    for side in (-1, 1):
        for k in range(n_half - 1, -1, -1) if side < 0 else range(n_half):
            y0, y1 = g["y0"] + k * span / n_half, g["y0"] + (k + 1) * span / n_half
            ya, yb = (y1, y0) if side < 0 else (y0, y1)
            a = to_ref(frame, c4(ya) if swept else g["x_line"], side * ya, g["z"])
            b = to_ref(frame, c4(yb) if swept else g["x_line"], side * yb, g["z"])
            ym = 0.5 * (y0 + y1)
            ref = to_ref(frame, c4(ym), side * ym, g["z"])
            sd = sub(to_ref(frame, c4(yb), side * yb, g["z"]), to_ref(frame, c4(ya), side * ya, g["z"]))
            alpha = 0.0 if linear else D(-1.5) + TAU_038 * elev
            out.append(Strip(a, b, ref, sd, (0.0, 0.0, 1.0), g["c0"] + (g["c1"] - g["c0"]) * (ym - g["y0"]) / span, alpha, surface="tail"))
    return out


def mirror_z(p, z):
    return (p[0], p[1], 2 * z - p[2])


def fin(n, g, frame, rud=0.0, swept=False, image=True):
    """The fin, root to tip, bound on the vertical line through its MAC quarter chord or on its swept quarter chord;
    its root on a reflection plane (an image fin mirrored at the root), or free."""
    xq0, xq1 = g["le0"] - 0.25 * g["c0"], g["le1"] - 0.25 * g["c1"]
    z_root = to_ref(frame, 0.0, 0.0, -g["h0"])[2]

    def c4(h):
        return to_ref(frame, xq0 + (h - g["h0"]) / (g["h1"] - g["h0"]) * (xq1 - xq0), 0.0, -h)

    out = []
    for k in range(n):
        ha, hb = g["h0"] + k * (g["h1"] - g["h0"]) / n, g["h0"] + (k + 1) * (g["h1"] - g["h0"]) / n
        a = c4(ha) if swept else to_ref(frame, g["x_line"], 0.0, -ha)
        b = c4(hb) if swept else to_ref(frame, g["x_line"], 0.0, -hb)
        hm = 0.5 * (ha + hb)
        c = g["c0"] + (hm - g["h0"]) / (g["h1"] - g["h0"]) * (g["c1"] - g["c0"])
        images = ((mirror_z(b, z_root), mirror_z(a, z_root)),) if image else ()
        out.append(Strip(a, b, c4(hm), sub(c4(hb), c4(ha)), (0.0, -1.0, 0.0), c, TAU_028 * rud, images=images, surface="fin"))
    return out


def station(x):
    """The loft's fuselage station at x, linearly interpolated: (top, bottom, half-width), heights above the datum."""
    for (x0, t0, b0, w0), (x1, t1, b1, w1) in zip(FUSELAGE, FUSELAGE[1:]):
        if x1 <= x <= x0:
            t = (x0 - x) / (x0 - x1)
            return t0 + t * (t1 - t0), b0 + t * (b1 - b0), w0 + t * (w1 - w0)
    raise ValueError(x)


def wing_height(y):
    """Option A's wing chord plane height above the datum at span station y (1.5 deg dihedral through the legacy point)."""
    return -(WING_POS[2] + (2.6 - y) * math.tan(W_DIH))


def datcom_sidewash(verbose=False):
    """(1 - d sigma / d beta) eta_v = 0.724 + 3.06 (S_v/S) / (1 + cos Lambda_c/4) + 0.4 z_w / h + 0.009 AR (USAF DATCOM, as
    given in F. H. Lutze's Virginia Tech AOE 3134 notes, "Roll and Yaw Moments and Stability", eq. 29). z_w: the wing root
    quarter chord below the fuselage centerline at its station; h: the fuselage's greatest height; both from the loft's
    fuselage stations, the wing root quarter chord at option A's height."""
    top, bottom, _ = station(WING_POS[0])
    h = max(t_ - b_ for _, t_, b_, _ in FUSELAGE)
    z_root = wing_height(0.0)
    z_w = 0.5 * (top + bottom) - z_root
    ar = B_REF**2 / S_REF
    k = 0.724 + 3.06 * (FIN_AREA / S_REF) / 2.0 + 0.4 * z_w / h + 0.009 * ar
    if verbose:
        print(f"DATCOM's sidewash factor: S_v/S {FIN_AREA / S_REF:.4f}, wing c/4 sweep 0, z_w {z_w:+.4f} m (root c/4 {z_root:.4f} above the datum,"
              f" fuselage centerline {0.5 * (top + bottom):.4f}), h {h:.2f} m, z_w/h {z_w / h:+.4f}, AR {ar:.3f}:"
              f" 0.724 {3.06 * FIN_AREA / S_REF / 2:+.4f} {0.4 * z_w / h:+.4f} {0.009 * ar:+.4f} = {k:.4f}")
        d = equivalent_diameter(WING_POS[0])
        ar_fin = 2 * (F_SPAN[1] - F_SPAN[0]) ** 2 / FIN_AREA  # the fin's aspect ratio on its reflection plane
        alt = 0.724 + 3.06 * (FIN_AREA / S_REF) / 2.0 + 0.4 * z_w / d + 0.009 * ar_fin
        print(f"  Grasmeyer's transcription (VPI-AOE-254, eq. 3-14: z_w over the fuselage's equivalent diameter {d:.4f}, and the fin's"
              f" aspect ratio, here {ar_fin:.2f} on its reflection plane, for the wing's): {alt:.4f}")
    return k


def equivalent_diameter(x, n=3600):
    """The diameter of the circle with the loft fuselage's cross-section area at x (Grasmeyer, VPI-AOE-254, eq. 3-22,
    after Roskam): the loft's ring (build_exterior.py, fuselage_surface_point) is a signed-power superellipse whose
    exponent the cabin and cowl blends lower; integrated by the shoelace formula."""
    top, bottom, half = station(x)
    hy = 0.5 * (top - bottom)
    cabin = math.exp(-(((x + 0.15) / 1.15) ** 2))
    cowl = min(1.0, max(0.0, (x - 1.02) / (2.17 - 1.02)))
    p = min(0.77, max(0.52, 0.77 - 0.19 * cabin - 0.12 * cowl))
    pts = []
    for i in range(n):
        ang = 2 * PI * i / n
        ca, sa = math.cos(ang), math.sin(ang)
        sy = ca * ((ca * ca + 0.04) / 1.04) ** (0.5 * (p - 1.0))
        sz = sa * ((sa * sa + 0.04) / 1.04) ** (0.5 * (p - 1.0))
        pts.append((hy * sy, half * sz))
    area = 0.5 * abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(pts, pts[1:] + pts[:1])))
    return math.sqrt(area / 0.7854)


def wing_height_increment(verbose=False):
    """(Delta Cl_beta)_zw = 1.2 sqrt(A) (z_w / b) (2 D / b) per radian: USAF DATCOM section 5.2.2.1's wing-height term, as
    Grasmeyer (VPI-AOE-254, 1998, eq. 3-23, after Roskam) transcribes it. z_w: the exposed root's quarter chord below the
    fuselage centerline (negative for this high wing); D: the fuselage's equivalent diameter at the wing root. The sign
    is the one that makes a high wing stabilizing (Grasmeyer prints the opposite sign with the same convention)."""
    top, bottom, _ = station(WING_POS[0])
    z_root = wing_height(FUSELAGE_SIDE)
    z_w = 0.5 * (top + bottom) - z_root
    d = equivalent_diameter(WING_POS[0])
    ar = B_REF**2 / S_REF
    k = 1.2 * math.sqrt(ar) * (z_w / B_REF) * (2 * d / B_REF)
    if verbose:
        dgam = -0.0005 * math.sqrt(ar) * (d / B_REF) ** 2 * 1.5 * 180 / PI
        print(f"DATCOM's wing-height increment: AR {ar:.3f}, b {B_REF} m, z_w {z_w:+.4f} m (exposed root c/4 at y {FUSELAGE_SIDE}:"
              f" {z_root:.4f} above the datum; fuselage centerline {0.5 * (top + bottom):.4f}), D {d:.4f} m: {k:+.5f} per rad")
        print(f"  DATCOM's fuselage effect on the dihedral (Grasmeyer eq. 3-21, -0.0005 sqrt(A) (D/b)^2 per deg^2, 1.5 deg), left out:"
              f" {dgam:+.5f} per rad")
    return k


K_SIGMA = datcom_sidewash()
K_ZW = wing_height_increment()


def body_increment(vinf):
    """The wing-height increment as a body-element rolling moment: Cl = K_ZW u v / |V|^2, u and v the aircraft's forward
    and rightward air-relative velocity (the freestream here runs aft and leftward). K_ZW beta at small angles; bounded,
    continuous, odd in v, zero at u = 0. The six coefficients (CX, CY, CZ, Cl, Cm, Cn)."""
    return (0.0, 0.0, 0.0, K_ZW * vinf[0] * -vinf[1] / dot(vinf, vinf), 0.0, 0.0)


def with_body(c, vinf):
    return tuple(x + y for x, y in zip(c, body_increment(vinf)))


def band_weight(n_half, cut=False):
    """A wing leg at y stands for the vorticity shed over |y| - w/2 to |y| + w/2; its weight in the fin's sidewash is the
    share of that interval outside the fuselage band |y| < FUSELAGE_SIDE. With `cut`, a leg is in or out whole."""
    w = W_SEMI / n_half
    if cut:
        return lambda q: 1.0 if abs(q[1]) > FUSELAGE_SIDE else 0.0
    return lambda q: min(1.0, max(0.0, (abs(q[1]) + 0.5 * w - FUSELAGE_SIDE) / w))


def evaluate(n_half, geo, vinf, rates=(0.0, 0.0, 0.0), ail=0.0, flap=0.0, elev=0.0, rud=0.0, wake_at_fin="band", k_sigma=None,
             tail_on=True, fin_on=True, linear=False):
    """The approved structure at steady state: the wing alone; the tail fed by the wing's wake; the fin fed by the wing's
    wake (`band`: weighted out inside the fuselage band; `cut`: legs inside it dropped whole; `all`: as it is) and
    DATCOM's factor on its sideslip. Returns
    (strip, circulation, onset, induced velocity) for every strip, the wake's velocity at each fin strip, and the datum."""
    k_sigma = K_SIGMA if k_sigma is None else k_sigma
    frame = geo["frame"]
    datum = to_ref(frame, 0.0, 0.0, 0.0)
    ws = wing(n_half, geo["rc"], geo["tc"], ail, flap, linear)
    ow = [onset(s.ref, vinf, rates, datum) for s in ws]
    gw, iw = solve(ws, ow)
    out = list(zip(ws, gw, ow, iw))
    if tail_on:
        ts = tail(n_half // 2, geo["tail"], frame, elev, linear=linear)
        down = induced_at(ws, gw, [s.cp for s in ts])
        ot = [add(onset(s.ref, vinf, rates, datum), d) for s, d in zip(ts, down)]
        gt, it = solve(ts, ot)
        out += list(zip(ts, gt, ot, it))
    side = []
    if fin_on:
        fs = fin(n_half // 2, geo["fin"], frame, rud)
        side = induced_at(ws, gw, [s.cp for s in fs], band_weight(n_half, wake_at_fin == "cut") if wake_at_fin in ("band", "cut") else None)
        vf = (vinf[0], k_sigma * vinf[1], vinf[2])
        of = [add(onset(s.ref, vf, rates, datum), d) for s, d in zip(fs, side)]
        gf, i_f = solve(fs, of)
        out += list(zip(fs, gf, of, i_f))
    return out, side, datum


def contributions(result, datum, mac):
    """Each strip's Kutta-Joukowski force with its onset and induced velocity, applied at its true quarter chord and split
    into lift (normal to its onset) and drag (along it): (surface, the lift's six coefficients, the drag's), body axes."""
    q, out = 0.5, []
    scale = (S_REF, S_REF, S_REF, S_REF * B_REF, S_REF * mac, S_REF * B_REF)
    for s, g, v, w in result:
        f = mul(cross(add(v, w), s.l), g)
        vh = unit(v)
        drag = mul(vh, dot(f, vh))
        parts = []
        for comp in (sub(f, drag), drag):
            m = cross(sub(s.ref, datum), comp)
            body = (-comp[0], comp[1], -comp[2], -m[0], m[1], -m[2])
            parts.append(tuple(x / (q * sc) for x, sc in zip(body, scale)))
        out.append((s.surface, parts[0], parts[1]))
    return out


def totals(parts):
    return tuple(sum(p[1][i] + p[2][i] for p in parts) for i in range(6))


def gross(parts):
    """Gate 4's G: per surface (two wing halves, two half-tails, the fin), the magnitudes of its lift's and of its drag's
    contribution to the coefficient, summed."""
    out = []
    for i in range(6):
        lift, drag = {}, {}
        for surf, lv, dv in parts:
            lift[surf] = lift.get(surf, 0.0) + lv[i]
            drag[surf] = drag.get(surf, 0.0) + dv[i]
        out.append(sum(abs(x) for x in lift.values()) + sum(abs(x) for x in drag.values()))
    return out


def classical(strips, g, w, vinf, sref):
    """CL and CDi as lifting-line theory states them: 2 sum(Gamma l) / (V S) and -2 sum(Gamma l w.n) / (V^2 S)."""
    V = norm(vinf)
    cl = 2 * sum(gi * norm(s.l) for gi, s in zip(g, strips)) / (V * sref)
    cdi = -2 * sum(gi * norm(s.l) * dot(wi, s.n) for gi, s, wi in zip(g, strips, w)) / (V * V * sref)
    return cl, cdi


def lift_slope(strips, vinf, angle, area, axis):
    """Force slope per unit area along `axis`, from Kutta-Joukowski with onset and induced velocity (linear sections)."""
    g, w = solve(strips, [vinf] * len(strips))
    f = (0.0, 0.0, 0.0)
    for s, gi, wi in zip(strips, g, w):
        f = add(f, mul(cross(add(vinf, wi), s.l), gi))
    return dot(f, axis) / (0.5 * area) / angle


def placement(geo):
    print("== Placement: wing and tail neutral point (a0 = 2 pi, no fuselage, no propwash; the tail fed one way) ==")
    for name, g, x_cg in (("A legacy placement", geo, 0.12), ("B the loft as drawn", loft_geometry(), W_ROOT_LE - 0.25 * W_ROOT_C)):
        for n in (16, 32):
            res, _, _ = evaluate(n, g, vel(D(1.0), 0.0), fin_on=False, linear=True)
            lift = [gi * norm(s.l) for s, gi, _, _ in res]
            x_np = sum(l_ * s.ref[0] for l_, (s, _, _, _) in zip(lift, res)) / sum(lift)
            print(f"{name}, wing {n}/half and tail {n // 2}/half: neutral point {x_np:.3f} m aft of the wing's c/4, CG {x_cg:.3f} m aft"
                  f" -> margin {100 * (x_np - x_cg) / g['mac']:+.1f}% MAC")


def loading(geo):
    print("== Spanwise loading, untwisted, alpha 8 deg: local cl over its peak, right half ==")
    for flap in (0.0, D(30)):
        res, _, _ = evaluate(16, geo, vel(D(8), 0.0), flap=flap, tail_on=False, fin_on=False)
        right = [(s.ref[1], 2 * gi / s.c) for s, gi, _, _ in res if s.ref[1] > 0]
        peak = max(c for _, c in right)
        print(f"flaps {math.degrees(flap):.0f}: " + " ".join(f"{y:.2f}:{c / peak:.3f}" for y, c in right))
    cl = {}
    for flap in (0.0, D(30)):
        res, _, _ = evaluate(16, geo, vel(D(4), 0.0), flap=flap, tail_on=False, fin_on=False)
        cl[flap] = classical([r[0] for r in res], [r[1] for r in res], [r[3] for r in res], vel(D(4), 0.0), S_REF)[0]
    print(f"linear Glauert flaps 30 at alpha 4: CL {cl[0.0]:.4f} -> {cl[D(30)]:.4f}, increment {cl[D(30)] - cl[0.0]:.4f};"
          f" legacy full flap at fixed alpha: {0.4 + 4.65 * 0.12 * D(30):.4f}")


def planar(n_half, semi, chord_at):
    out, width = [], semi / n_half
    for side in (-1, 1):
        for k in range(n_half - 1, -1, -1) if side < 0 else range(n_half):
            y0, y1 = k * width, (k + 1) * width
            ya, yb = (-y1, -y0) if side < 0 else (y0, y1)
            a, b = (0.0, ya, 0.0), (0.0, yb, 0.0)
            out.append(Strip(a, b, mul(add(a, b), 0.5), sub(b, a), (0.0, 0.0, 1.0), chord_at(0.5 * (y0 + y1))))
    return out


def gate2():
    print("== Gate 2's reference: errors of equal-span strips against theory ==")
    alpha = D(1.0)
    vinf = vel(alpha, 0.0)

    def measure(st):
        g, w = solve(st, [vinf] * len(st))
        sref = sum(s.c * norm(s.l) for s in st)
        cl, cdi = classical(st, g, w, vinf, sref)
        return cl, cdi, B_REF**2 / sref

    for ar in (4.0, 7.483, 10.0):
        c0 = 4 * B_REF / (PI * ar)
        res = {}
        for n in (12, 16, 32, 64):
            cl, cdi, ar_d = measure(planar(n, B_REF / 2, lambda y: c0 * math.sqrt(max(0.0, 1 - (2 * y / B_REF) ** 2))))
            res[n] = (cl / alpha / (2 * PI / (1 + 2 / ar_d)) - 1, cdi * PI * ar_d / cl**2 - 1)
        ext = tuple(2 * res[64][i] - res[32][i] for i in range(2))
        print(f"elliptic AR {ar}: " + "  ".join(f"N{n} CLa {100 * e[0]:+.3f}% 1/e {100 * e[1]:+.3f}%" for n, e in res.items())
              + f"  extrapolated CLa {100 * ext[0]:+.3f}% 1/e {100 * ext[1]:+.3f}%")
    for ar in (6.0, 7.483):
        cla, inv_e = glauert_rectangular(ar)
        cla2, inv_e2 = glauert_rectangular(ar, terms=160)
        res = {}
        for n in (12, 16, 32, 64):
            cl, cdi, _ = measure(planar(n, B_REF / 2, lambda y: B_REF / ar))
            res[n] = (cl / alpha / cla - 1, cdi * PI * ar / cl**2 / inv_e - 1)
        ext = tuple(2 * res[64][i] - res[32][i] for i in range(2))
        print(f"rectangular AR {ar}: Glauert CLa {cla:.5f}/rad 1/e {inv_e:.5f} (160 terms {cla2:.5f}, {inv_e2:.5f});"
              f" tau {(2 * PI / cla - 1) * ar / 2 - 1:.4f} delta {inv_e - 1:.4f}")
        print("   " + "  ".join(f"N{n} CLa {100 * e[0]:+.3f}% 1/e {100 * e[1]:+.3f}%" for n, e in res.items())
              + f"  extrapolated CLa {100 * ext[0]:+.3f}% 1/e {100 * ext[1]:+.3f}%")


def gate3(geo):
    print("== Gate 3's reference: the 1-norm condition of each linear system, alpha 4 ==")
    frame, v = geo["frame"], vel(D(4), 0.0)
    for n in (16, 32):
        parts = []
        for name, st in (("wing", wing(n, geo["rc"], geo["tc"])), ("tail", tail(n // 2, geo["tail"], frame)), ("fin", fin(n // 2, geo["fin"], frame))):
            _, m, _ = system(st, [v] * len(st))
            parts.append(f"{name} {len(st)} strips {cond1(m):.2f}")
        print(f"wing {n}/half: " + "; ".join(parts))


GRID_RATE = 2 / B_REF


def grid_cases():
    """Gate 4's grid without its trim and ground-effect points: (name, alpha, beta, rates, controls)."""
    cases = []
    for flaps, alphas in ((0, (-4, 0, 4, 8, 12)), (10, (-4, 0, 4, 8)), (30, (-4, 0, 4))):
        for a in alphas:
            cases.append((f"alpha {a}, flaps {flaps}", a, 0, (0, 0, 0), dict(flap=D(flaps))))
    for a in (0, 4, 8):
        for b in (-10, -5, 5, 10):
            cases.append((f"alpha {a}, beta {b}", a, b, (0, 0, 0), {}))
        for x in (-0.05, 0.05):
            cases.append((f"alpha {a}, p^ {x}", a, 0, (x * GRID_RATE, 0, 0), {}))
            cases.append((f"alpha {a}, r^ {x}", a, 0, (0, 0, x * GRID_RATE), {}))
        for x in (-0.02, 0.02):
            cases.append((f"alpha {a}, q^ {x}", a, 0, (0, x * 2 / 1.4864, 0), {}))
        for d in (-20, -10, 10, 20):
            cases.append((f"alpha {a}, aileron {d}", a, 0, (0, 0, 0), dict(ail=D(d))))
        for d in (-25, -10, 10, 25):
            cases.append((f"alpha {a}, elevator {d}", a, 0, (0, 0, 0), dict(elev=D(d))))
            cases.append((f"alpha {a}, rudder {d}", a, 0, (0, 0, 0), dict(rud=D(d))))
    cases.append(("alpha 4, beta 10, aileron 20, rudder -25", 4, 10, (0, 0, 0), dict(ail=D(20), rud=D(-25))))
    cases.append(("alpha 8, p^ 0.05, r^ 0.05, aileron -20, elevator -25", 8, 0, (0.05 * GRID_RATE, 0, 0.05 * GRID_RATE), dict(ail=D(-20), elev=D(-25))))
    cases.append(("alpha 0, beta -10, flaps 30, rudder 25", 0, -10, (0, 0, 0), dict(flap=D(30), rud=D(25))))
    return cases


LABELS = ("CX", "CY", "CZ", "Cl", "Cm", "Cn")


def gate4(geo):
    print("== Gate 4's reference: the trainer, wing 12/16/32 per half, tail and fin at half the wing's count ==")
    cases = grid_cases()
    worst16 = {lab: (0.0, "") for lab in LABELS}
    worst12 = {lab: (0.0, "") for lab in LABELS}
    failures = []
    for name, a, b, rates, kw in cases:
        c, G = {}, None
        for n in (12, 16, 32):
            v = vel(D(a), D(b))
            res, _, datum = evaluate(n, geo, v, rates, **kw)
            parts = contributions(res, datum, geo["mac"])
            c[n] = with_body(totals(parts), v)
            if n == 32:
                G = gross(parts)
        for i, lab in enumerate(LABELS):
            d16, d12 = abs(c[16][i] - c[32][i]), abs(c[12][i] - c[32][i])
            if G[i] > 1e-9:
                worst16[lab] = max(worst16[lab], (d16 / G[i], name))
                worst12[lab] = max(worst12[lab], (d12 / G[i], name))
            if d16 > 0.025 * G[i] + 1e-9 or d16 > d12 + 0.002 * G[i] + 1e-9:
                failures.append(f"{name} {lab}")
    print(f"{len(cases)} cases (the grid without its trim and ground-effect points); the worst |C16 - C32| / G, then |C12 - C32| / G:")
    for lab in LABELS:
        print(f"  {lab}: {100 * worst16[lab][0]:.2f}% ({worst16[lab][1]}); {100 * worst12[lab][0]:.2f}% ({worst12[lab][1]})")
    print(f"cases outside 2.5% G or with 16 worse than 12: {failures if failures else 'none'}")
    print("rows: C at 32 (the wing-height increment included; G is the strips' alone), then |C16 - C32|, |C12 - C32| and |C16 - C64| over G:")
    rows = (("alpha 4", 4, 0, (0, 0, 0), {}, ("CZ", "Cm")),
            ("alpha 4, beta 10", 4, 10, (0, 0, 0), {}, ("CY", "Cl", "Cn")),
            ("alpha 4, p^ 0.05", 4, 0, (0.05 * GRID_RATE, 0, 0), {}, ("CY", "Cl", "Cn")),
            ("alpha 4, r^ 0.05", 4, 0, (0, 0, 0.05 * GRID_RATE), {}, ("CY", "Cl", "Cn")),
            ("alpha 4, rudder 10", 4, 0, (0, 0, 0), dict(rud=D(10)), ("CY", "Cl", "Cn")),
            ("alpha 4, aileron 10", 4, 0, (0, 0, 0), dict(ail=D(10)), ("Cl", "Cn")),
            ("alpha 4, flaps 30", 4, 0, (0, 0, 0), dict(flap=D(30)), ("CZ", "Cm")),
            ("alpha 4, elevator -10", 4, 0, (0, 0, 0), dict(elev=D(-10)), ("CZ", "Cm")))
    for name, a, b, rates, kw, labs in rows:
        c, G = {}, None
        for n in (12, 16, 32, 64):
            v = vel(D(a), D(b))
            res, _, datum = evaluate(n, geo, v, rates, **kw)
            parts = contributions(res, datum, geo["mac"])
            c[n] = with_body(totals(parts), v)
            if n == 32:
                G = gross(parts)
        cells = []
        for lab in labs:
            i = LABELS.index(lab)
            cells.append(f"{lab} {c[32][i]:+.5f}: {100 * abs(c[16][i] - c[32][i]) / G[i]:.2f}, {100 * abs(c[12][i] - c[32][i]) / G[i]:.2f},"
                         f" {100 * abs(c[16][i] - c[64][i]) / G[i]:.2f}% G")
        print(f"  {name}: " + "; ".join(cells))


def fin_evidence(geo):
    frame = geo["frame"]
    print("== The fin and tail alone: bound lines (a0 = 2 pi) ==")
    for swept, image in ((True, True), (True, False), (False, True), (False, False)):
        row = []
        for n in (4, 6, 8, 16, 32, 64):
            row.append(f"{n}:{lift_slope(fin(n, geo['fin'], frame, swept=swept, image=image), vel(0.0, D(1.0)), D(1.0), FIN_AREA, (0.0, -1.0, 0.0)):.4f}")
        print(f"fin, side-force slope per fin area, bound {'on the swept c/4' if swept else 'on the vertical through the MAC c/4'},"
              f" root {'reflected' if image else 'free'}: " + " ".join(row))
    for swept in (True, False):
        row = []
        for n in (4, 8, 16, 32, 64):
            v = vel(D(1.0), 0.0)
            row.append(f"{n}:{lift_slope(tail(n, geo['tail'], frame, swept=swept, linear=True), v, D(1.0), TAIL_AREA, (-math.sin(D(1.0)), 0.0, math.cos(D(1.0)))):.4f}")
        print(f"tail, lift slope per tail area, bound {'on the swept c/4' if swept else 'on the line through the MAC c/4'}: " + " ".join(row))
    print("== The fin: the wing's wake at its strips, v/V (fin-chord-weighted mean, then largest), the wing alone ==")
    for name, v, rates in (("alpha 4, beta 10", vel(D(4), D(10)), (0, 0, 0)), ("alpha 4, p^ 0.05", vel(D(4), 0.0), (0.05 * GRID_RATE, 0, 0)),
                           ("alpha 4, r^ 0.05", vel(D(4), 0.0), (0, 0, 0.05 * GRID_RATE))):
        for rule in ("all", "band"):
            cells = []
            for n in (12, 16, 32, 64):
                res, side, _ = evaluate(n, geo, v, rates, wake_at_fin=rule, tail_on=False)
                fs = [s for s, _, _, _ in res if s.surface == "fin"]
                sw = [d[1] for d in side]
                mean = sum(s.c * x for s, x in zip(fs, sw)) / sum(s.c for s in fs)
                cells.append(f"{n}/{n // 2} {mean:+.5f} {max(abs(x) for x in sw):.4f}")
            print(f"{name}, wing legs {'all' if rule == 'all' else 'outside the fuselage band'}: " + "; ".join(cells))
    print("== The fin's own side force at alpha 4, p^ 0.05, with the tail (wing 12/16/32/64 per half): the band cut or weighted ==")
    for rule in ("cut", "band"):
        cy = {}
        for n in (12, 16, 32, 64):
            res, _, datum = evaluate(n, geo, vel(D(4), 0.0), (0.05 * GRID_RATE, 0, 0), wake_at_fin=rule)
            cy[n] = totals([p for p in contributions(res, datum, geo["mac"]) if p[0] == "fin"])[1]
        print(f"legs {'in or out whole' if rule == 'cut' else 'weighted by share'}: CY_fin " + " ".join(f"{n}:{cy[n]:+.6f}" for n in cy)
              + f"; 16 vs 32 {100 * (cy[16] / cy[32] - 1):+.2f}%, 32 vs 64 {100 * (cy[32] / cy[64] - 1):+.2f}%")
    print("== The fin's lift slope per fin area, per radian, against other estimates ==")
    slope = {n: lift_slope(fin(n, geo["fin"], frame), vel(0.0, D(1.0)), D(1.0), FIN_AREA, (0.0, -1.0, 0.0)) for n in (8, 16, 32, 64)}
    ext = 2 * slope[64] - slope[32]
    g = geo["fin"]
    h = g["h1"] - g["h0"]
    ar = 2 * h * h / FIN_AREA
    tan_half = ((g["le0"] - 0.5 * g["c0"]) - (g["le1"] - 0.5 * g["c1"])) / h
    cos_q = math.cos(math.atan(((g["le0"] - 0.25 * g["c0"]) - (g["le1"] - 0.25 * g["c1"])) / h))

    def helmbold(a):
        return 2 * PI * a / (2 + math.sqrt(a * a * (1 + tan_half**2) + 4))

    ar_ph = 1.55 * h * h / FIN_AREA
    print(f"the lifting line (reflected root, sections normal to the c/4): 8 strips {slope[8]:.3f}, 16 {slope[16]:.3f}, extrapolated {ext:.3f}")
    print(f"Prandtl, elliptic, AR {ar:.2f}: {2 * PI / (1 + 2 / ar):.3f}; with the section slope times cos of the c/4 sweep"
          f" ({math.degrees(math.acos(cos_q)):.1f} deg): {2 * PI * cos_q / (1 + 2 * cos_q / ar):.3f}")
    print(f"Helmbold-Diederich (DATCOM's form, half-chord sweep {math.degrees(math.atan(tan_half)):.1f} deg): AR {ar:.2f} {helmbold(ar):.3f};"
          f" at Perkins and Hage's effective AR, 1.55 b^2/S = {ar_ph:.2f}: {helmbold(ar_ph):.3f}; the legacy fin 2.9")
    ar_t = (2 * T_SPAN[1]) ** 2 / TAIL_AREA
    print(f"the tail, AR {ar_t:.2f}: Prandtl elliptic {2 * PI / (1 + 2 / ar_t):.3f}, Helmbold {2 * PI * ar_t / (2 + math.sqrt(ar_t**2 + 4)):.3f}")
    datcom_sidewash(verbose=True)
    print(f"the fin's slope against sideslip with it: 8 strips {slope[8] * K_SIGMA:.3f}, extrapolated {ext * K_SIGMA:.3f}")


def roll_evidence(geo):
    print("== The dihedral effect, Cl_beta per radian (beta 1 deg, wing 16 and 32 per half) ==")
    wing_height_increment(verbose=True)
    for a in (0, 4, 8):
        cells = []
        for n in (16, 32):
            v = vel(D(a), D(1.0))
            res, _, datum = evaluate(n, geo, v, (0, 0, 0))
            parts = contributions(res, datum, geo["mac"])
            by = {}
            for surf, lv, dv in parts:
                key = surf.split()[0]
                by[key] = by.get(key, 0.0) + (lv[3] + dv[3]) / D(1.0)
            strips = sum(by.values())
            inc = body_increment(v)[3] / D(1.0)
            cells.append(f"{n}: wing {by['wing']:+.4f} tail {by['tail']:+.4f} fin {by['fin']:+.4f} strips {strips:+.4f},"
                         f" increment {inc:+.4f}, total {strips + inc:+.4f}")
        print(f"alpha {a}: " + "; ".join(cells))
    legacy = -2.9 * FIN_AREA * -FIN_POS[2] / (S_REF * B_REF)
    print(f"the legacy model: {legacy:+.4f}, its fin alone (slope 2.9, 1.8 m2, 0.8 m above the dry CG, no thrust);"
          " its wing halves' angles ignore the lateral velocity, so they add none")


if __name__ == "__main__":
    geo = profile()
    placement(geo)
    loading(geo)
    gate2()
    gate3(geo)
    gate4(geo)
    fin_evidence(geo)
    roll_evidence(geo)
