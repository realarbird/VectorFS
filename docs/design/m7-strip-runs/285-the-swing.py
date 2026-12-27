"""The seconds after full controls on the estimates and on the fitted air, beside the recorded spins.

    git show 9e8e58bf:docs/design/spins-cr168438.tsv > spins.tsv
    python3 -I docs/design/m7-strip-runs/285-the-swing.py spins.tsv docs/design/m7-strip-runs

It reads runs 285 and 286 with run 284's script. Signs are its way: sideslip under 0 is wind from outside
the turn.
"""
import importlib.util
import os
import sys

NAMES = ("α, °", 0), ("sideslip, °", 1), ("pitch rate, °/s", 3), ("yaw rate, °/s", 4), ("roll rate, °/s", 2)


def main():
    spins, runs = sys.argv[1:]
    spec = importlib.util.spec_from_file_location("swing", os.path.join(runs, "284-the-swing.py"))
    swing = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(swing)
    h = f"{runs}/285-h-for-two-turns-on-both-airs.txt", "H, the handbook's without the aileron"
    r = f"{runs}/286-the-other-entries-on-both-airs.txt", "R, the recorded one"
    flights = [("spin 9", swing.recorded(spins, "9", 1.0)), ("spin 10", swing.recorded(spins, "10", 8.0))]
    for letter, (path, entry) in (("H", h), ("R", r)):
        for fuel in (5, 82, 144):
            for side in ("left", "right"):
                for air in ("the estimates", "the fitted air"):
                    title = f"{air}, 2 turn(s), {fuel} kg, {side}, {entry}"
                    short = f"{letter} {fuel} {side}, {'today' if air == 'the estimates' else 'fitted'}"
                    flights.append((short, swing.ours(path, title)))
    for name, i in NAMES:
        print(f"\n{name}, by the time since full controls, s")
        print(f"{'':22}" + "".join(f"{t:6.1f}" for t in swing.TIMES))
        for flight, rows in flights:
            print(
                f"{flight:22}"
                + "".join(f"{rows[t][i]:+6.0f}" if t in rows else "     ." for t in swing.TIMES)
            )
    print("\nin the first 6 s: the greatest α and when; the most wind from outside and when; the least pitch rate and when")
    for flight, rows in flights:
        rows = {t: x for t, x in rows.items() if 0 <= t <= 6}
        top = max(rows, key=lambda t: rows[t][0])
        out, down = (min(rows, key=lambda t: rows[t][i]) for i in (1, 3))
        print(
            f"{flight:22} {rows[top][0]:4.0f}° at {top:.1f}; {rows[out][1]:+4.0f}° at {out:.1f}; "
            f"{rows[down][3]:+4.0f}°/s at {down:.1f}"
        )


main()
