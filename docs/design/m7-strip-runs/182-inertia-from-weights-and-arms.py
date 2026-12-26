# A 172's inertia from its own weights and arms: m7-inertia-from-weights-and-arms.md, items, bands and
# loads as fixed there at 543b09ab. x is aft of the firewall, y to the side, z up from our datum, m.
from math import sqrt

LB = 0.45359237
MAC, MAC_LE = 1.49352, 0.65786
EMPTY, EMPTY_AT = 1423.6 * LB, 39.2 * 0.0254
DATUM_AFT = MAC_LE + 0.25 * MAC + 0.12  # our body datum: 0.12 m behind the wing's quarter chord
SPAN, ROOT, TIP = 10.92, 1.5903, 1.1092 # the strips' planform: straight to y 2.75 m, then tapered

MIDDLE = dict(wing_at=.42, wing_z=.8, wing_power=2, tail=27.7, tail_x=5.75, shell=114.8, cabin=.65,
              engine=193.7, engine_x=-.42, controls_x=1.5, rest_x=.7, fuel_y=1.7)
BANDS = dict(wing_at=(.38, .46), wing_z=(.7, .9), wing_power=(3, 0), tail=(22, 33), tail_x=(5.5, 6.0),
             shell=(95, 135), cabin=(.75, .55), engine=(175, 210), engine_x=(-.52, -.32),
             controls_x=(.8, 2.5), rest_x=(.55, .85), fuel_y=(1.2, 2.2))

def wing_radius2(power, n=2000):
    num = den = 0.0
    for i in range(n):
        y = (i + .5) / n * SPAN / 2
        c = ROOT if y < 2.75 else ROOT + (TIP - ROOT) * (y - 2.75) / (SPAN / 2 - 2.75)
        num += c ** power * y * y; den += c ** power
    return num / den

# An item: mass, x, y, z, then its own mean squares of x, y and z about its middle.
def item(m, x, z, xx=0., yy=0., zz=0., y=0.): return (m, x, y, z, xx, yy, zz)

def empty(v):
    gear = 54.2
    nose_x, main_x = DATUM_AFT - 1.4, DATUM_AFT + .25
    # The cone thins to nothing from 2.9 to 6.2 m: its middle is a third of the way, its spread L^2/18.
    items = [
        item(106.6, MAC_LE + v['wing_at'] * MAC, v['wing_z'], (.25 * MAC) ** 2, wing_radius2(v['wing_power'])),
        item(v['tail'], v['tail_x'], .35, .3 ** 2, 1.0, .4 ** 2),
        item(v['shell'] * v['cabin'], 1.45, 0., 2.9 ** 2 / 12, .25, .25),
        item(v['shell'] * (1 - v['cabin']), 2.9 + 3.3 / 3, 0., 3.3 ** 2 / 18, .0625, .0625),
        item(gear / 3, nose_x, -1.02), item(gear / 3, main_x, -1.08, y=1.22), item(gear / 3, main_x, -1.08, y=-1.22),
        item(v['engine'], v['engine_x'], -.05, .09, .09, .09),
        item(14.1, v['controls_x'], .2, 1.0, 1.5 ** 2, 0.),
    ]
    rest = EMPTY - sum(i[0] for i in items)
    rest_x = (EMPTY * EMPTY_AT - sum(i[0] * i[1] for i in items)) / rest
    items.append(item(rest, rest_x, -.1, v['rest_x'] ** 2, .35 ** 2, .35 ** 2))
    return items, rest, rest_x

def person(x, y): return item(77.1, x, -.1, .09, .09, .09, y)
def fuel(m, v): return [item(m / 2, 1.214, .85, 0., 0., 0., s * v['fuel_y']) for s in (-1, 1)]
FRONT = [person(34 * .0254, -.25), person(34 * .0254, .25)]

def total(items):
    m = sum(i[0] for i in items)
    x, y, z = (sum(i[0] * i[k] for i in items) / m for k in (1, 2, 3))
    xx, yy, zz = (sum(i[0] * ((i[k] - c) ** 2 + i[k + 3]) for i in items) for k, c in ((1, x), (2, y), (3, z)))
    return m, x, z, (yy + zz, xx + zz, xx + yy)

def load(name, v):
    items, rest, rest_x = empty(v)
    _, x, z, _ = total(items)
    over = 837.93 - EMPTY
    if name == 'empty': pass
    elif name == 'L1': items += FRONT + fuel(over - 154.2, v)
    elif name == 'L2': items += FRONT[:1] + fuel(228 * LB, v) + [item(over - 77.1 - 228 * LB, x, z)]
    elif name == 'L3': items += FRONT + [item(over - 154.2, 1.85, -.1)]
    else:  # our dry airplane: the empty one scaled, or the extra with all the rest
        extra = 762.0 - EMPTY
        if name == 'dry, scaled': items = [(i[0] * 762 / EMPTY, *i[1:]) for i in items]
        else: items.append(item(extra, rest_x, -.1, v['rest_x'] ** 2, .35 ** 2, .35 ** 2))
        items += FRONT + [person(1.85, 0.), item(251 - 3 * 77.1, 2.41, -.1)]
    return total(items)

MAKER, OTHER = (1395, 1480, 2563), (1285, 1825, 2667)
_, rest, rest_x = empty(MIDDLE)
print(f"all the rest: {rest:.1f} kg at {rest_x:.2f} m aft; the check wants 0.3 to 2.2")
ends = [empty({**MIDDLE, k: e})[2] for k, b in BANDS.items() for e in b]
print(f"  over the bands, one at a time: {min(ends):.2f} to {max(ends):.2f} m")
for name in ('empty', 'L1', 'L2', 'L3', 'dry, scaled', 'dry, extra inside'):
    m, x, z, mid = load(name, MIDDLE)
    down, up, sdown, sup, most = [0.] * 3, [0.] * 3, [0.] * 3, [0.] * 3, [(0., '')] * 3
    for k, b in BANDS.items():
        moved = [load(name, {**MIDDLE, k: e})[3] for e in b]
        for a in range(3):
            d = [q[a] - mid[a] for q in moved]
            lo, hi = min(d + [0.]), max(d + [0.])
            down[a] += lo * lo; up[a] += hi * hi; sdown[a] += lo; sup[a] += hi
            most[a] = max(most[a], (hi - lo, k))
    print(f"\n{name}: {m:.0f} kg, CG {x:.3f} m aft, {z:+.2f} m up")
    for a, axis in enumerate(('roll', 'pitch', 'yaw')):
        lo, hi = mid[a] - sqrt(down[a]), mid[a] + sqrt(up[a])
        fits = ''
        if name[0] == 'L':
            fits = '; ' + ', '.join(f"{who} {v[a]} {'fits' if lo <= v[a] <= hi else 'is outside'}"
                                    for who, v in (("the maker's", MAKER), ("the other", OTHER)))
        print(f"  {axis}: {mid[a]:.0f}, band {lo:.0f} to {hi:.0f}, outer {mid[a]+sdown[a]:.0f} to {mid[a]+sup[a]:.0f}"
              f"{fits}; the most from {most[a][1]}, {most[a][0]:.0f}")
    print(f"  roll less pitch {mid[0]-mid[1]:+.0f}")
