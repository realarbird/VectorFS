"""The heading hold's linear model, for m7-strip-heading-hold.md, run H2.

Reads the matrices that the patch's h2_the_linear_model prints, closes the autopilot's loop round
them tick by tick, as the engine does, and prints the swing's growth and period: as it is, with each
part taken out alone, and with each of the airplane's derivatives put back to 75 kt's.
Standard library only: python3 101-heading-hold-linear.py <the matrices>
"""
import cmath
import math
import sys

DT = 1.0 / 120.0
LAG = 0.09
N = 13
ROLL, PITCH, YAW, U, V, W, P, Q, R, ELEVATOR, AILERON, RUDDER, RPM = range(N)
LATERAL = {ROLL, YAW, V, P, R, AILERON, RUDDER}
LAW = {"heading": 1.4, "kp": 2.5, "ki": 0.15, "kd": 0.4, "beta": 2.5, "yaw": 0.6}


def zeros(n, m):
    return [[0.0] * m for _ in range(n)]


def eye(n):
    return [[float(i == j) for j in range(n)] for i in range(n)]


def mul(a, b):
    columns = list(zip(*b))
    return [[sum(x * y for x, y in zip(row, c) if x and y) for c in columns] for row in a]


def plus(a, b, k=1.0):
    return [[x + k * y for x, y in zip(r, s)] for r, s in zip(a, b)]


def eigenvalues(a):
    """Francis's idea in its plainest form: complex, shifted QR on the Hessenberg form."""
    n = len(a)
    a = [[complex(x) for x in row] for row in a]
    # Balanced first, by powers of two.
    done = False
    while not done:
        done = True
        for i in range(n):
            c = sum(abs(a[j][i]) for j in range(n) if j != i)
            r = sum(abs(a[i][j]) for j in range(n) if j != i)
            if c == 0 or r == 0:
                continue
            f, s = 1.0, c + r
            while c < r / 2:
                c, r, f = c * 2, r / 2, f * 2
            while c >= r * 2:
                c, r, f = c / 2, r * 2, f / 2
            if c + r < 0.95 * s:
                done = False
                for j in range(n):
                    a[j][i] *= f
                for j in range(n):
                    a[i][j] /= f
    for k in range(n - 2):
        p = max(range(k + 1, n), key=lambda i: abs(a[i][k]))
        if a[p][k] == 0:
            continue
        a[p], a[k + 1] = a[k + 1], a[p]
        for row in a:
            row[p], row[k + 1] = row[k + 1], row[p]
        for i in range(k + 2, n):
            m = a[i][k] / a[k + 1][k]
            if m:
                a[i] = [x - m * y for x, y in zip(a[i], a[k + 1])]
                for row in a:
                    row[k + 1] += m * row[i]
    out, hi, tries = [], n - 1, 0
    while hi >= 0:
        lo = hi
        while lo > 0 and abs(a[lo][lo - 1]) > 1e-15 * (abs(a[lo][lo]) + abs(a[lo - 1][lo - 1])):
            lo -= 1
        if lo == hi:
            out.append(a[hi][hi])
            hi, tries = hi - 1, 0
            continue
        tries += 1
        if tries > 300:
            raise ArithmeticError("the QR iteration doesn't converge")
        p, q, r, s = a[hi - 1][hi - 1], a[hi - 1][hi], a[hi][hi - 1], a[hi][hi]
        half, root = (p + s) / 2, cmath.sqrt(((p - s) / 2) ** 2 + q * r)
        shift = min((half + root, half - root), key=lambda x: abs(x - s))
        if tries % 11 == 10:
            shift += abs(r)
        turns = []
        for i in range(lo, hi + 1):
            a[i][i] -= shift
        for i in range(lo, hi):
            x, y = a[i][i], a[i + 1][i]
            size = math.hypot(abs(x), abs(y))
            c, z = (x / size, y / size) if size else (1.0, 0.0)
            turns.append((c, z))
            for j in range(i, hi + 1):
                u, v = a[i][j], a[i + 1][j]
                a[i][j] = c.conjugate() * u + z.conjugate() * v if size else u
                a[i + 1][j] = -z * u + c * v if size else v
        for i, (c, z) in zip(range(lo, hi), turns):
            if z == 0 and c == 1.0:
                continue
            for j in range(lo, min(i + 2, hi) + 1):
                u, v = a[j][i], a[j][i + 1]
                a[j][i] = u * c + v * z
                a[j][i + 1] = -u * z.conjugate() + v * c.conjugate()
        for i in range(lo, hi + 1):
            a[i][i] += shift
    return out


def eigenvector(a, value):
    """Two rounds of inverse iteration."""
    n = len(a)
    x = [1.0 + 0.1j * i for i in range(n)]
    for _ in range(2):
        m = [[complex(a[i][j]) - (value * (1 + 1e-9) if i == j else 0) for j in range(n)] + [x[i]] for i in range(n)]
        for k in range(n):
            p = max(range(k, n), key=lambda i: abs(m[i][k]))
            m[k], m[p] = m[p], m[k]
            for i in range(k + 1, n):
                f = m[i][k] / m[k][k]
                if f:
                    m[i] = [u - f * v for u, v in zip(m[i], m[k])]
        for k in reversed(range(n)):
            x[k] = (m[k][n] - sum(m[k][j] * x[j] for j in range(k + 1, n))) / m[k][k]
        size = max(abs(v) for v in x)
        x = [v / size for v in x]
    return x


class Case:
    def __init__(self, words):
        self.name = words[1]
        self.said = dict(zip(words[2::2], map(float, words[3::2])))
        self.columns = {"A": {}, "T": {}, "C": {}, "G": {}}

    def finish(self):
        turn = lambda k, rows: [list(r) for r in zip(*[self.columns[k][j] for j in sorted(self.columns[k])])] or zeros(rows, 0)
        self.a, self.c = turn("A", N), turn("C", 4)
        m = len(self.tau)
        self.t = turn("T", m) if m else []
        self.g = turn("G", N) if m else zeros(N, 0)


def read(path):
    cases = []
    for line in open(path, encoding="utf-8"):
        words = line.split()
        if not words:
            continue
        # The first line shares its line with the test's name.
        if "case" in words and "alpha" in words:
            cases.append(Case(words[words.index("case") :]))
        elif words[0] == "tau" and cases:
            cases[-1].tau = [float(x) for x in words[2:]]
        elif words[0] in ("A", "T", "C", "G") and cases and words[1].isdigit():
            cases[-1].columns[words[0]][int(words[1])] = [float(x) for x in words[2:]]
    for case in cases:
        case.finish()
    return cases


def closed(case, law=LAW, a=None, g=None, t=None, lag=LAG):
    """One tick of everything: the state, the wake's memory, the integral and the last error."""
    a = [row[:] for row in (a or case.a)]
    g, t, m = g if g is not None else case.g, t if t is not None else case.t, len(case.tau)
    b = zeros(N, 2)
    for i, (at, limit) in enumerate([(AILERON, case.said["aileron"]), (RUDDER, case.said["rudder"])]):
        b[at][i] = limit / lag
        a[at] = [0.0] * N
        a[at][at] = -1.0 / lag
    # The four stages of RK4 on a linear rate, the commands and the memory held.
    r, s, power = eye(N), zeros(N, N), eye(N)
    for k in range(1, 5):
        s = plus(s, power, DT / math.factorial(k))
        power = mul(power, [[DT * x for x in row] for row in a])
        r = plus(r, power, 1.0 / math.factorial(k))
    sb, sg = mul(s, b), mul(s, g) if m else zeros(N, 0)
    roll, heading, beta, yaw = case.c
    size = N + m + 2
    integral, last = N + m, N + m + 1
    error = [-law["heading"] * h - x for h, x in zip(heading, roll)]
    aileron = [(law["kp"] + law["ki"] * DT + law["kd"] / DT) * e for e in error]
    rudder = [law["beta"] * x - law["yaw"] * y for x, y in zip(beta, yaw)]
    z = zeros(size, size)
    for i in range(N):
        for j in range(N):
            z[i][j] = r[i][j] + sb[i][0] * aileron[j] + sb[i][1] * rudder[j]
        for j in range(m):
            z[i][N + j] = sg[i][j]
        z[i][integral] = sb[i][0] * law["ki"]
        z[i][last] = -sb[i][0] * law["kd"] / DT
    if m:
        after = mul(t, z[:N])
        for i in range(m):
            keep = math.exp(-DT / case.tau[i])
            z[N + i] = [(1 - keep) * x for x in after[i]]
            z[N + i][N + i] += keep
    for j in range(N):
        z[integral][j] = DT * error[j]
        z[last][j] = error[j]
    z[integral][integral] = 1.0
    return z


def modes(z):
    """Growth per s, period and the lateral part of every swing from 0.3 to 60 s."""
    out = []
    for value in eigenvalues(z):
        if abs(value) < 1e-6 or value.imag <= 1e-9:
            continue
        s = cmath.log(value) / DT
        period = 2 * math.pi / s.imag
        if 0.3 <= period <= 60.0:
            x = eigenvector(z, value)
            bank, pitch = abs(x[ROLL]) ** 2, abs(x[PITCH]) ** 2
            out.append((s.real, period, bank / (bank + pitch) if bank + pitch else 0.0))
    return sorted(out, reverse=True)


def worst(z):
    lateral = [m for m in modes(z) if m[2] > 0.5]
    return "%+.4f/s, %5.2f s" % lateral[0][:2] if lateral else "no swing"


def out_of(m, *places):
    m = [row[:] for row in m]
    for i, j in places:
        m[i][j] = 0.0
    return m


def main():
    cases = read(sys.argv[1])
    law = lambda **k: {**LAW, **k}
    off = law(heading=0, kp=0, ki=0, kd=0, beta=0, yaw=0)
    print("every lateral swing: growth per s, period, s")
    for case in cases:
        head = "%s, %g kt, flaps %g, alpha %.1f, step %g" % (
            case.name, case.said["kt"], case.said["flaps"], case.said["alpha"], case.said["step"])
        for name, which in (("the heading hold", LAW), ("nobody", off)):
            found = [m for m in modes(closed(case, which)) if m[2] > 0.5]
            print("%s | %s | %s" % (head, name, "; ".join("%+.4f, %.2f" % m[:2] for m in found)))
    of = {(c.name, c.said["kt"], c.said["flaps"], c.said["step"]): c for c in cases}
    taken = [
        ("the whole", {}),
        ("no heading: the bank held level", {"law": law(heading=0)}),
        ("no integral", {"law": law(ki=0)}),
        ("no roll-rate term", {"law": law(kd=0)}),
        ("half the bank's gain", {"law": law(kp=1.25)}),
        ("no ailerons", {"law": law(heading=0, kp=0, ki=0, kd=0)}),
        ("no sideslip to the rudder", {"law": law(beta=0)}),
        ("no yaw rate to the rudder", {"law": law(yaw=0)}),
        ("no rudder", {"law": law(beta=0, yaw=0)}),
    ]
    for step in (1.0, 30.0):
        for kt in (60.0, 65.0, 70.0):
            case, better = of[("strips", kt, 0.0, step)], of[("strips", 75.0, 0.0, step)]
            fin = [i for i in range(len(case.tau)) if case.g[V][i]]
            print("\nthe strips, %g kt, step %g: the least stable lateral swing, one part taken out" % (kt, step))
            parts = taken + [
                ("the wake with no lag", {"a": plus(case.a, mul(case.g, case.t)), "g": zeros(N, len(case.tau))}),
                ("the surfaces with almost no lag", {"lag": 0.01}),
                ("no yaw from the ailerons", {"a": out_of(case.a, (R, AILERON))}),
                ("nor from their wake on the fin", {"a": out_of(case.a, (R, AILERON)), "t": out_of(case.t, *[(i, AILERON) for i in fin])}),
                ("no roll from the rudder", {"a": out_of(case.a, (P, RUDDER))}),
                ("no roll from sideslip", {"a": out_of(case.a, (P, V))}),
                ("no yaw from roll rate", {"a": out_of(case.a, (R, P))}),
                ("no roll from yaw rate", {"a": out_of(case.a, (P, R))}),
                ("no link to pitch and speed", {"a": out_of(case.a, *[(i, j) for i in range(N) for j in range(N) if (i in LATERAL) != (j in LATERAL)])}),
            ]
            for name, k in parts:
                print("  %-36s %s" % (name, worst(closed(case, **k))))
            print("  one derivative put to 75 kt's:")
            for name, i, j in (
                ("roll by roll rate", P, P), ("roll by the ailerons", P, AILERON), ("roll by yaw rate", P, R),
                ("roll by sideslip", P, V), ("roll by the rudder", P, RUDDER), ("yaw by roll rate", R, P),
                ("yaw by the ailerons", R, AILERON), ("yaw by yaw rate", R, R), ("yaw by sideslip", R, V),
                ("yaw by the rudder", R, RUDDER), ("side force by sideslip", V, V),
            ):
                a = [row[:] for row in case.a]
                a[i][j] = better.a[i][j]
                print("  %-36s %s | %.4g for %.4g" % (name, worst(closed(case, a=a)), a[i][j], case.a[i][j]))


if __name__ == "__main__":
    main()
