"""What the tailplane's height does, by hand sums on the profile's own reference (m7-tail-height.md).
Standard library only: python3 -I docs/design/m7-strip-runs/279-tail-height.py
Linear lifting lines as m7-strip-reference.py has them: no body, no propeller, no stall. So the changes are to be
read here and not the totals. Heights are body z, down, from the datum."""
import contextlib
import importlib.util
import io
import math
import pathlib

here = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("reference", here.parent / "m7-strip-reference.py")
R = importlib.util.module_from_spec(spec)
with contextlib.redirect_stdout(io.StringIO()):
    spec.loader.exec_module(R)
    GEO = R.profile()

IN, D, N = 0.0254, math.radians, 16
HUB_Z, WING_Z, TAIL_Z = -0.02, -0.75, 0.05
W = 1157 * 9.80665

print("== 1. The drawings, inches ==")
# Figure 6-1, page 6-5, read by pixel at 600 dpi against its own scale (7.788 px/in up, 7.755 along).
axis, tail_qc = 3.5, 15.2                      # waterlines: the spinner's middle; the tail's quarter chord
root_qc, tip_qc = 32.8 - 0.25 * 2.3, 37.8      # the wing's
wing_qc = root_qc + (2.60 - 0.55) / (5.3 - 0.55) * (tip_qc - root_qc)   # at the mean chord's station, 2.60 m out
print(f"Figure 6-1: the tail {tail_qc - axis:.1f} over the propeller's axis, the wing's mean chord {wing_qc - axis:.1f};"
      f" the wing over the tail {wing_qc - tail_qc:.1f}")
print(f"  its dihedral from root to tip {math.degrees(math.atan((tip_qc - root_qc) * IN / 4.75)):.2f} deg")
hub_printed = 11.25 + 38.0 - (58.2 + 38.9) * math.sin(D(5.0))     # over the mains' tires, the fuselage level
print(f"  the axis over the mains' tires {axis + 38.8:.1f}; by the printed clearance and 5 deg {hub_printed:.1f}:"
      f" its heights are {100 * ((axis + 38.8) / hub_printed - 1):+.0f}%")
front = hub_printed / ((4969 - 4689.5) / 7.954)
print(f"Figure 1-1, front view: the tail {(4689.5 - 4613) / 7.954:.1f} as drawn; its heights want x {front:.2f} -> {front * (4689.5 - 4613) / 7.954:.1f}")
by_eye, tall = 20.5 / 78.8 / IN, 190 / 78.8
print(f"F 172N, Figure 1-1, side view, by eye: the tail {by_eye:.1f} as drawn; it's {tall:.2f} m tall there and 2.68 printed: {by_eye * 2.68 / tall:.1f}")
FROM_AXIS = HUB_Z - (tail_qc - axis) * IN
FROM_WING = WING_Z + (wing_qc - tail_qc) * IN
print(f"ours: the tail {(HUB_Z - TAIL_Z) / IN:+.1f} over the axis, the wing {(HUB_Z - WING_Z) / IN:.1f}, the wing over the tail {(TAIL_Z - WING_Z) / IN:.1f}")
print(f"so the tail belongs at z {FROM_AXIS:+.3f} by the propeller's axis and {FROM_WING:+.3f} by the wing: {TAIL_Z - FROM_AXIS:.2f} and {TAIL_Z - FROM_WING:.2f} m higher")
CASES = [("today", TAIL_Z), ("by the wing", FROM_WING), ("by the axis", FROM_AXIS)]


def geometry(z):
    return {**GEO, "tail": {**GEO["tail"], "z": z}}


def wing_at(cl, flap):
    """The wing alone at a lift coefficient: its angle, strips and circulations."""
    lo, hi = D(-10), D(30)
    for _ in range(40):
        a = 0.5 * (lo + hi)
        res, _, _ = R.evaluate(N, GEO, R.vel(a, 0.0), flap=flap, tail_on=False, fin_on=False)
        got = R.classical([r[0] for r in res], [r[1] for r in res], [r[3] for r in res], R.vel(a, 0.0), R.S_REF)[0]
        lo, hi = (a, hi) if got < cl else (lo, a)
    return a, [r[0] for r in res], [r[1] for r in res]


def downwash(strips, g, z, turn=0.0):
    """The mean downwash angle over the tail, deg, by chord. `turn` leans the wing's wake up by that angle, so that it
    leaves along the air and not along the body."""
    tail = R.tail(N // 2, geometry(z)["tail"], GEO["frame"])
    s, c = math.sin(turn), math.cos(turn)
    rot = lambda p: (p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s)
    pts = [t.cp for t in tail]
    if turn:
        old = [(k.a, k.b) for k in strips]
        for k in strips:
            k.a, k.b = rot(k.a), rot(k.b)
        pts = [rot(p) for p in pts]
    v = R.induced_at(strips, g, pts)
    if turn:
        for k, (a, b) in zip(strips, old):
            k.a, k.b = a, b
        v = [(w[0] * c - w[2] * s, w[1], w[2] * c + w[0] * s) for w in v]
    area = sum(t.c for t in tail)
    return -math.degrees(sum(w[2] * t.c for w, t in zip(v, tail)) / area)


print("\n== 2. The wing's downwash at the tail, deg ==")
print("flaps, CL | today's height | the change, by the wing, by the axis | the same with the wake leaving along the air")
for flap, cls in ((0, (0.3, 0.6, 1.0, 1.54)), (10, (1.0, 1.73)), (30, (1.0, 1.88))):
    for cl in cls:
        a, strips, g = wing_at(cl, D(flap))
        e = [downwash(strips, g, z) for _, z in CASES]
        t = [downwash(strips, g, z, a) for _, z in CASES]
        print(f"{flap:>2}, {cl:.2f} | {e[0]:.2f} | {e[1] - e[0]:+.2f} {e[2] - e[0]:+.2f} | {t[0]:.2f}, {t[1] - t[0]:+.2f} {t[2] - t[0]:+.2f}  (alpha {math.degrees(a):.1f})")

print("\n== 3. The neutral point, wing and tail alone, % of the mean chord ==")
np = []
for name, z in CASES:
    res, _, _ = R.evaluate(N, geometry(z), R.vel(D(1.0), 0.0), fin_on=False, linear=True)
    lift = [gi * R.norm(s.l) for s, gi, _, _ in res]
    np.append(100 * sum(l * s.ref[0] for l, (s, _, _, _) in zip(lift, res)) / sum(lift) / GEO["mac"])
    print(f"{name}: {np[-1]:.1f} behind the quarter chord ({np[-1] - np[0]:+.1f})")

print("\n== 4. Trimmed: the angle and the elevator, deg, and the change ==")


def trimmed(z, cl, flap):
    """The angle and the elevator (down is +) that give the airplane's lift and no moment about the datum."""
    geo = geometry(z)

    def loads(a, e):
        res, _, datum = R.evaluate(N, geo, R.vel(a, 0.0), flap=flap, elev=e, fin_on=False)
        t = R.totals(R.contributions(res, datum, geo["mac"]))
        return -t[2] * math.cos(a) + t[0] * math.sin(a), t[4], -t[0] * math.cos(a) - t[2] * math.sin(a), res
    a, e, h = D(3), D(0), 1e-4
    for _ in range(12):
        L, M, _, _ = loads(a, e)
        La, Ma, _, _ = loads(a + h, e)
        Le, Me, _, _ = loads(a, e + h)
        j = [(La - L) / h, (Le - L) / h, (Ma - M) / h, (Me - M) / h]
        d = j[0] * j[3] - j[1] * j[2]
        a, e = a + ((cl - L) * j[3] + M * j[1]) / d, e + (-M * j[0] - (cl - L) * j[2]) / d
    L, M, CD, res = loads(a, e)
    tail = 2 * sum(gi * R.norm(s.l) for s, gi, _, _ in res if s.surface.startswith("tail")) / R.S_REF
    return math.degrees(a), math.degrees(e), CD, tail


for flap, cls in ((0, (0.3, 0.6, 1.0, 1.54)), (10, (1.73,)), (30, (1.0, 1.88))):
    for cl in cls:
        rows = [trimmed(z, cl, D(flap)) for _, z in CASES]
        b = rows[0]
        print(f"flaps {flap:>2}, CL {cl:.2f}: today {b[0]:.2f}, {b[1]:+.2f}; the tail's lift {b[3]:+.4f} of CL; induced CD {b[2]:.5f} | "
              + " | ".join(f"{r[0] - b[0]:+.3f}, {r[1] - b[1]:+.2f}; tail {r[3] - b[3]:+.5f}; CD {r[2] - b[2]:+.6f}" for r in rows[1:]))
print("  one degree of the tail's incidence is worth", f"{1 / R.TAU_038:.2f} deg of elevator")

print("\n== 5. The slipstream at the tail: the share of a half-tail inside it, and the drag it adds ==")
A = math.pi * 0.965 ** 2
for name, kt, thrust, rho in (("climb, 74 kt", 74, 1900.0, 1.225), ("cruise, 120 kt", 120, 1100.0, 0.963), ("stall, 50 kt, idle", 50, 0.0, 1.225)):
    v = kt * 0.514444
    k = thrust / (rho * A)
    vi = k / (v + math.sqrt(v * v + 2 * k))
    xi = 1.865 + 4.25
    du = vi * (1 + xi / math.hypot(0.965, xi))
    rs = 0.965 * math.sqrt((v + vi) / (v + du))
    out = []
    for _, z in CASES:
        off = z - HUB_Z
        share = math.sqrt(max(0.0, rs * rs - off * off)) / 1.72
        dq = 0.5 * rho * ((v + du) ** 2 - v * v)
        out.append((share, 0.0080 * 3.6 * dq * share))
    total = 0.5 * rho * v * v * R.S_REF * 0.031 + 2 * W * W / (rho * v * v * math.pi * 11.0 ** 2 * 0.8)
    print(f"{name}: radius {rs:.2f} m, {du:.1f} m/s faster | " + " | ".join(f"{n} {s:.3f}, {d:.2f} N" for (n, _), (s, d) in zip(CASES, out))
          + f" | the whole airplane's drag about {total:.0f} N")

print("\n== 6. The tail's strike with the struts out, deg ==")
for name, mains_x, mains_z in (("version 1", -0.25, 1.38), ("version 2", -0.327, 1.088)):
    strike = lambda x, z: math.degrees(math.atan((mains_z - z) / (-x + mains_x)))
    ring = strike(-4.615, -0.078)
    print(f"{name}: our corner {strike(-5.1918, TAIL_Z):.1f}; the corner raised {strike(-5.1918, FROM_WING):.1f} and {strike(-5.1918, FROM_AXIS):.1f}; the ring {ring:.1f}")

print("\n== 7. Beside it: the tail's incidence as Figure 6-1 draws it ==")
print(f"from its nose (station 199.2, waterline 14.4) to its hinge (227.4, 16.2): {-math.degrees(math.atan((16.2 - 14.4) / 28.2)):.1f} deg;"
      f" to its end (248.3, 17.5): {-math.degrees(math.atan((17.5 - 14.4) / 49.1)):.1f}. Ours is -1.5")
