#!/usr/bin/env python3
"""The hand sum behind docs/design/m7-low-speed-thrust.md: our propeller's thrust beside a measured
two-blade propeller's, and what the difference does to the sea-level take-off roll. It's a sum along
one line (thrust, drag, rolling resistance), not a flight. Python's standard library only."""
import math

DIAMETER, MASS, WING, G = 1.93, 2550 * 0.45359237, 16.2, 9.80665
KNOT, FOOT, SEA_LEVEL = 0.514444, 0.3048, 1.225
A6, A7 = 0.9321821568713419, 0.981381383512529  # the frozen air file's thrust and power factors
HANDBOOK_FT, FLOWN_FT, LIFT_OFF_KT = 960, 1166.18, 58.7  # page iii; run 31; run ST10 on version 2
CLIMB_J = 0.49
END, POWER = 0.42, 1.1  # the shape proposed

# NACA Report 640, figure 8: propeller 5868-9, Clark Y, two blades, read by eye at V/nD 0, 0.1 ... 0.7.
MEASURED = {15: [.099, .096, .089, .078, .064, .048, .033, .018],
            20: [.104, .104, .104, .102, .093, .081, .069, .054]}


def smoothstep(a, b, x):
    t = max(0.0, min(1.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def ours(j):
    """aerodynamics.rs's thrust coefficient, for j up to 0.85, times A6."""
    return A6 * (0.065 + 0.005 * smoothstep(0, 0.4, j) + 0.073 * j - 0.143 * j * j)


def power(j):
    return A7 * (0.06 - 0.022183073826246576 * j + 0.058567973629838316 * j**2 - 0.07998938158019016 * j**3)


def measured(degrees, j):
    i = min(int(j / 0.1), 6)
    at = [t[i] + (t[i + 1] - t[i]) * (j / 0.1 - i) for t in (MEASURED[15], MEASURED[20])]
    return at[0] + (at[1] - at[0]) * (degrees - 15) / 5


def turns(v, density=SEA_LEVEL):
    """Turns a second at full throttle: the engine's power against the propeller's."""
    n = 38.0
    for _ in range(60):
        shaft = 134226 * (n / 45) * (1 - 0.32 * (n / 45 - 0.8) ** 2) / 0.9872 * density / SEA_LEVEL
        n += 0.3 * ((shaft / (power(v / (n * DIAMETER)) * density * DIAMETER**5)) ** (1 / 3) - n)
    return n


def roll_ft(ct, cd, friction=0.018, cl=0.35, dt=0.01):
    v = x = 0.0
    while v < LIFT_OFF_KT * KNOT:
        n = turns(v)
        q = 0.5 * SEA_LEVEL * v * v * WING
        net = ct(v / (n * DIAMETER)) * SEA_LEVEL * n * n * DIAMETER**4 - q * cd - friction * max(0, MASS * G - q * cl)
        v += net / MASS * dt
        x += v * dt
    return x / FOOT


def main():
    low, high = 0.0, 0.3
    for _ in range(25):
        cd = (low + high) / 2
        low, high = (cd, high) if roll_ft(ours, cd) < FLOWN_FT else (low, cd)
    print(f"the drag coefficient that gives run 31's {FLOWN_FT:.0f} ft: {cd:.3f}")
    over = lambda ct, **k: 100 * (roll_ft(ct, cd, **k) / HANDBOOK_FT - 1)
    print("J, ours, measured at 17.5, 18.5 and 20 degrees")
    for i in range(8):
        print(f"{i/10:.1f} {ours(i/10):.4f} " + " ".join(f"{measured(d, i/10):.4f}" for d in (17.5, 18.5, 20)))
    for degrees in (17.5, 18.5, 20):
        k = ours(CLIMB_J) / measured(degrees, CLIMB_J)
        shape = [measured(degrees, j / 10) * k / ours(j / 10) for j in range(6)]
        fall = [round((r - 1) / (shape[0] - 1), 2) for r in shape]
        swapped = over(lambda j: measured(degrees, j) * k if j < CLIMB_J else ours(j))
        print(f"{degrees} degrees, scaled to ours at J {CLIMB_J}: static x{shape[0]:.2f}, falling as {fall}; roll {swapped:+.1f}%")
    fall = lambda j: max(0, 1 - j / END) ** POWER
    print("the shape proposed:", [round(fall(j / 10), 2) for j in range(6)])
    for k in (1, 1.2, 1.4, 1.5, 1.55, 1.6, 1.7):
        print(f"static x{k}: {over(lambda j: ours(j) * (1 + (k - 1) * fall(j))):+.1f}%")
    print(f"rolling resistance 0.009 in place of 0.018: {over(ours, friction=0.009):+.1f}%")
    print("the training climbs, by their first speed (the flown ones are gate LT2's):")
    for feet, kias, oat in ((0, 74, -20), (0, 74, 40), (2000, 73, 20), (4000, 73, 0), (6000, 73, 20), (10000, 72, 0), (12000, 72, -20)):
        density = 101325 * (1 - 2.25577e-5 * feet * FOOT) ** 5.25588 / (287.05 * (oat + 273.15))
        v = kias * KNOT * math.sqrt(SEA_LEVEL / density)
        print(f"{feet} ft, {kias} KIAS, {oat} C: J {v / (turns(v, density) * DIAMETER):.3f}")


main()
