"""The seconds after full controls: the recorded spins beside ours, from outputs already committed.

    git show 9e8e58bf:docs/design/spins-cr168438.tsv > spins.tsv
    python3 -I docs/design/m7-strip-runs/284-the-swing.py spins.tsv docs/design/m7-strip-runs

Signs are its way, as in m7-why-it-skids.md: sideslip under 0 is wind from outside the turn.
"""
import csv
import math
import re
import sys

KT, DEG = 1852.0 / 3600.0, math.pi / 180.0
# The vanes' place ahead of the CG and above it, m, and the factor on the plotted yaw rate: run 282's.
AHEAD, ABOVE, YAW = 1.5, 0.9, 1.65
TIMES = [0.5 * i for i in range(13)]


def recorded(path, spin, full):
    """Every half second from full controls: α, β, both at the CG, p, q and r; and β as plotted."""
    out = {}
    for r in csv.DictReader(open(path), delimiter="\t"):
        if r["spin"] != spin:
            continue
        x = {k: float(v) for k, v in r.items()}
        # Both spins are to the left, so its way is minus theirs.
        p, q, rr = -x["p"], x["q"], -x["r"] * YAW
        v = (x["KTAS_L"] + x["KTAS_R"]) / 2 * KT
        a, b = (x["alpha_L"] + x["alpha_R"]) / 2, -(x["beta_L"] + x["beta_R"]) / 2
        # In its own way's axes the vanes' sideways speed is the CG's and r × ahead + p × above.
        sideways = v * math.sin(b * DEG) - (rr * AHEAD + p * ABOVE) * DEG
        down = v * math.cos(b * DEG) * math.sin(a * DEG) + q * DEG * AHEAD
        ahead = v * math.cos(b * DEG) * math.cos(a * DEG) - q * DEG * ABOVE
        at = math.atan2(down, ahead) / DEG, math.atan2(sideways, math.hypot(down, ahead)) / DEG
        out[round(x["s"] - full, 1)] = (*at, p, q, rr, b, a)
    return out


def ours(path, title):
    """The rows of one flight from the first with full stick and rudder."""
    text = open(path).read().split(f"\n== {title} ==\n", 1)[1].split("\n== ", 1)[0]
    row = re.compile(
        r"^ *([\d.]+) \| ([\d.]+) kt, α (-?[\d.]+)°, β ([-+][\d.]+)°, p q r ([-+]\d+) ([-+]\d+) ([-+]\d+).*"
        r"\| +(-?[\d.]+) +(-?[\d.]+) +(-?[\d.]+) +([\d.]+) (\w+)$"
    )
    out, full = {}, None
    for line in text.split("\n"):
        m = row.match(line)
        if not m or m[12] != "in":
            continue
        t, _, a, b, p, q, r, elevator, _, rudder = map(float, m.groups()[:10])
        if full is None and elevator >= 0.99 and abs(rudder) >= 0.99:
            full = t
        if full is not None:
            out[round(t - full, 1)] = (a, b, p, q, r)
    return out


def main():
    spins, runs = sys.argv[1:]
    a280, a283 = f"{runs}/280-spins-without-the-aileron.txt", f"{runs}/283-a-yaw-added-by-hand.txt"
    r = "R, the recorded one"
    flights = [
        ("spin 9", recorded(spins, "9", 1.0)),
        ("spin 10", recorded(spins, "10", 8.0)),
        *((f"R, {f} kg, left", ours(a280, f"2 turn(s), {f} kg, left, {r}")) for f in (5, 82, 144)),
        ("H, 82 kg, left", ours(a283, "2 turns, 82 kg, left, as it is")),
        ("H with S", ours(a283, "2 turns, 82 kg, left, S, the grip on the sideslip")),
        ("H with W", ours(a283, "2 turns, 82 kg, left, W, the wing's yaw taken back")),
    ]
    for name, i in (("α, °", 0), ("sideslip, °", 1), ("pitch rate, °/s", 3), ("yaw rate, °/s", 4), ("roll rate, °/s", 2)):
        print(f"\n{name}, by the time since full controls, s")
        print(f"{'':16}" + "".join(f"{t:6.1f}" for t in TIMES))
        for flight, rows in flights:
            print(f"{flight:16}" + "".join(f"{rows[t][i]:+6.0f}" if t in rows else "     ." for t in TIMES))
    print("\nin the first 6 s: the greatest α and when; the most wind from outside and when; the least pitch rate and when")
    for flight, rows in flights:
        rows = {t: x for t, x in rows.items() if 0 <= t <= 6}
        top, out, down = (max(rows, key=lambda t: rows[t][0]), *(min(rows, key=lambda t: rows[t][i]) for i in (1, 3)))
        print(
            f"{flight:16} {rows[top][0]:4.0f}° at {top:.1f}; {rows[out][1]:+4.0f}° at {out:.1f}; "
            f"{rows[down][3]:+4.0f}°/s at {down:.1f}"
        )
    print("\nas the vanes read, without the correction: α and the sideslip")
    for flight, rows in flights[:2]:
        for i, name in ((6, "α"), (5, "β")):
            print(f"{flight:14}{name:2}" + "".join(f"{rows[t][i]:+6.0f}" if t in rows else "     ." for t in TIMES))


if __name__ == "__main__":
    main()
