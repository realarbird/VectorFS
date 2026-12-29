"""SPD with ALT at slow speed, on paper (docs/design/m8-autopilot-slow-speed-hold.md).

The airplane is a point with lift, drag and a quick pitch, and the autopilot's vertical and speed holds are written out
again as crates/vfs-sim/src/autopilot.rs has them on law 2. Law 3 is the plan's. The numbers of the airplane are fitted to
flights of today's law, in flown.txt. Run: python3 paper.py"""
import math

G, KT, DEG, FT, DT = 9.80665, 0.514444, math.pi / 180, 0.3048, 1 / 120
# By the flaps' stop: the angle of no lift, the angle at 60 kt, and the throttle for level flight by airspeed.
FLAPS = [
    (-3.46, 10.965, [(56, .60), (58, .585), (59, .560), (60, .5475), (61, .5422), (62, .5379), (63, .5346), (65, .5302), (67, .5283), (70, .5291), (75, .539), (80, .56)]),
    (-6.22, 8.154, [(54, .61), (56, .59), (58, .5696), (60, .5570), (62, .5494), (65, .5441), (70, .5467), (75, .56)]),
    (-8.97, 5.323, [(54, .66), (56, .6226), (58, .6023), (60, .5951), (62, .5916), (65, .5921), (70, .6050), (75, .63)]),
    (-11.71, 2.485, [(52, .77), (54, .7303), (56, .6693), (58, .6642), (60, .6642), (62, .6665), (65, .6759), (70, .7041), (75, .74)]),
]
# Where today's autopilot lets go for its stall reading, by the flaps' stop, and for its airspeed, 26 m/s (50.5 kt).
STALLS = (15.5, 14.0, 11.9, 9.5)
# The plan's slowest: the wing's angle, whatever the flaps, and the airspeed.
LIMIT, FLOOR = 10.0, 60.0
LAG_S, BAND, CAP = 2.0, 1.5, 68.0
LIGHT, SEEDS = 1 / 3, (172, 114_650, 3_123_124_719, 3_190_065_193)

clamp = lambda x, a, b: min(max(x, a), b)


def between(table, x):
    pairs = list(zip(table, table[1:]))
    (a, p), (b, q) = next((pair for pair in pairs if x <= pair[1][0]), pairs[-1])
    return p + (q - p) * (x - a) / (b - a)


def older_air(turbulence, seed):
    """`wind_at`'s gusts along the path and downward, m/s."""
    i, p = 3 * turbulence, seed * 1.37e-5
    return lambda t: (i * math.sin(.71 * t + p), .6 * i * math.sin(1.7 * t + 1.9 * p))


def fly(kt, law=3, start=75.0, flaps=0, seconds=600, air=None, sigma=.943, weight=1.0, power=1.0, vs=None, bank=0.0, cap=CAP):
    """When it lets go, if it does, and the most, the least and each quarter second's airspeed and throttle."""
    zero, sixty, table = FLAPS[flaps]
    air = air or (lambda t: (0.0, 0.0))
    tas = 1 / math.sqrt(sigma)
    v, climb, height, t = start * KT * tas, 0.0, 0.0, 0.0
    pitch = kept = (zero + (sixty - zero) * weight / (start / 60) ** 2) * DEG
    trim = engine = between(table, start)
    integral, slowest_wanted, along = 0.0, None, air(0)[0]
    out = dict(off=None, angle=0.0, slowest=99.0, low=0.0, high=0.0, asked=0.0, rows=[], ticks=[])
    for tick in range(int(seconds / DT)):
        t = tick * DT
        was, (along, down) = along, air(t)
        ias = v / tas
        angle = (pitch - climb - down / v) / DEG
        out['angle'], out['slowest'] = max(out['angle'], angle), min(out['slowest'], ias / KT)
        out['low'], out['high'] = max(out['low'], -height / FT), max(out['high'], height / FT)
        if angle > STALLS[flaps] or ias < 26:
            out['off'] = t
            break
        # The angle it comes to at 60 kt with this load on the wing, or 10° if that's less.
        limit = min(LIMIT, zero + max(0, angle - zero) * (ias / (FLOOR * KT)) ** 2)
        asked = kt * KT
        if law == 3:
            # The airspeed at which the wing would carry this load at 10°, or 60 kt if that's more.
            now = max(FLOOR * KT, ias * math.sqrt(max(0, angle - zero) / (LIMIT - zero)))
            slowest_wanted = now if slowest_wanted is None else slowest_wanted + (now - slowest_wanted) * DT / LAG_S
            asked = max(asked, min(slowest_wanted, cap * KT))
        out['asked'] = max(out['asked'], asked / KT)
        wanted = clamp(-height * .045, -4, 4) if vs is None else clamp(vs, -5, 5)
        if wanted > 0:
            wanted = clamp(wanted + .6 * min(0, ias - asked), -2, wanted)
        past = law == 3 and angle > limit
        if past and wanted > 0:
            wanted *= clamp((limit + BAND - angle) / BAND, 0, 1)
        line = math.atan2(wanted, max(25, v))
        short = line - climb
        if past:
            short = min(short, (limit + BAND - angle) * DEG)
        target = clamp(line + kept, -10 * DEG, 15 * DEG)
        kept = clamp(kept + short * DT / 5, -10 * DEG, 15 * DEG)
        error = asked - ias
        after = clamp(integral + error * DT, -1 / .012, 1 / .012)
        raw = .07 * error + .012 * after + trim
        throttle = clamp(raw, 0, 1)
        if raw == throttle or (error > 0) != (raw > throttle):
            integral = after
        engine += (throttle - engine) * DT / .7
        out['ticks'].append((ias, angle, throttle, pitch, asked))
        pitch += (target - pitch) * DT / .3
        load = (ias / (60 * KT)) ** 2 * (angle - zero) / (sixty - zero) / weight
        drag = .55 * (62 * KT / ias) ** 2 * weight * (max(0, load) ** 2 - 1)
        v += (1.93 * (min(engine, power) - between(table, ias / KT)) / weight - drag - G * math.sin(climb)) * DT + (along - was)
        climb += (load * math.cos(bank * DEG) - math.cos(climb)) * G / v * DT
        height += v * math.sin(climb) * DT
        if tick % 30 == 0:
            out['rows'].append((t, ias / KT, throttle, v * math.sin(climb) / FT * 60))
    return out


def told(name, seeds=SEEDS, turbulence=LIGHT, **case):
    for law in (2, 3):
        flown = [fly(law=law, air=older_air(turbulence, seed), **case) for seed in (seeds if turbulence else SEEDS[:1])]
        off = [r['off'] for r in flown if r['off'] is not None]
        ends = [row for r in flown for row in r['rows'][-240:]]
        print(f"{name:42} law {law}: {len(off)} of {len(flown)} let go{f', first at {min(off):.0f} s' if off else ''}; at most "
              f"{max(r['angle'] for r in flown):.1f}°, slowest {min(r['slowest'] for r in flown):.1f} kt, {max(r['low'] for r in flown):.0f} ft low, "
              f"asks {max(r['asked'] for r in flown):.1f} kt at most; last minute {sum(r[1] for r in ends) / len(ends):.1f} kt, {sum(r[3] for r in ends) / len(ends):.0f} ft/min")


WEIGHTS = ((1.0, '1,157 kg'), (.888, '1,027 kg'))


def same(name, seeds=SEEDS, turbulence=LIGHT, **case):
    """How long law 3 is law 2 to the bit, against when law 2 is first under 60 kt or over 10 degrees."""
    told_ = []
    for seed in seeds if turbulence else seeds[:1]:
        two, three = (fly(law=law, air=older_air(turbulence, seed), **case) for law in (2, 3))
        parts = next((i for i, (a, b) in enumerate(zip(two['ticks'], three['ticks'])) if a[:4] != b[:4]), None)
        leaves = next((i for i, (ias, angle, *_) in enumerate(two['ticks']) if ias < FLOOR * KT or angle > LIMIT), None)
        told_.append((parts, leaves, two['slowest'], two['angle'], three['asked']))
    say = lambda i: 'never' if i is None else f'{i * DT:.2f} s'
    ok = all(p is None or (l is not None and p >= l) for p, l, *_ in told_)
    print(f"{name:46} {'as asked' if ok else 'NOT AS ASKED'}: parts {', '.join(say(p) for p, *_ in told_)}; law 2 under 60 kt or over 10° {', '.join(say(l) for _, l, *_ in told_)}; "
          f"law 2's slowest {min(t[2] for t in told_):.1f} kt, most {max(t[3] for t in told_):.1f}°; law 3 asks {max(t[4] for t in told_):.1f} kt at most")


if __name__ == '__main__':
    print('How good it is: slowing from 75 kt in still air on law 2, flown (flown.txt) and here')
    for flaps, kt, was in [(0, 59, 'on, 14.7°'), (0, 58, 'off at 22 s'), (0, 55, 'off at 19 s'), (1, 57, 'on, 13.0°'), (1, 56, 'off at 22 s'), (2, 56, 'on, 10.1°'), (2, 54, 'off at 22 s'), (3, 54, 'on, 8.5°'), (3, 53, 'off at 19 s')]:
        r = fly(kt, law=2, flaps=flaps, seconds=240)
        print(f"  flaps {flaps}, {kt} kt: {was} | " + (f"on, {r['angle']:.1f}°" if r['off'] is None else f"off at {r['off']:.0f} s"))
    print('\nGate 1')
    for kt in (60, 58):
        told(f'{kt} kt from trim', kt=kt, start=kt)
    print('\nGate 2')
    same('flaps up, 65 kt, still', turbulence=0, kt=65, start=65, seconds=300)
    same('flaps up, 75 kt', kt=75, start=75, seconds=300)
    same('flaps up, 65 kt', kt=65, start=65, seconds=300)
    for weight, kg in WEIGHTS:
        for flaps in (1, 2, 3):
            for air in (0, LIGHT):
                same(f"{kg}, flaps {flaps}, 65 kt{'' if air else ', still'}", turbulence=air, kt=65, start=65, flaps=flaps, weight=weight, seconds=300)
        same(f'{kg}, flaps 3, 65 kt, 3° down', kt=65, start=65, flaps=3, weight=weight, vs=-1.75, seconds=300)
        same(f'{kg}, flaps 3, 60 kt', kt=60, start=65, flaps=3, weight=weight, seconds=300)
    print('\nGate 3')
    for weight, kg in WEIGHTS:
        for flaps in (0, 1, 2, 3):
            for kt in (58, 50):
                told(f'{kg}, flaps {flaps}, {kt} kt from 75', kt=kt, flaps=flaps, weight=weight, seconds=300)
    for flaps in (0, 3):
        told(f'65 kt in a 25° bank, flaps {flaps}', kt=65, start=65, bank=25, flaps=flaps, seconds=300)
        told(f'50 kt in a 25° bank, flaps {flaps}', kt=50, start=65, bank=25, flaps=flaps, seconds=300)
    print('\nGate 4: a minute of light turbulence, then still. The swing of each 40 s after it, kt')
    for kt, flaps in ((58, 0), (60, 0), (62, 0), (58, 3)):
        for law in (2, 3):
            rough = older_air(LIGHT, 172)
            r = fly(kt, law=law, flaps=flaps, start=60 if kt < 60 else kt, seconds=302, air=lambda t: tuple(w * clamp((62 - t) / 2, 0, 1) for w in rough(t)))
            swings = [[row[1] for row in r['rows'] if a <= row[0] < a + 40] for a in range(62, 300, 40)]
            print(f'  {kt} kt, flaps {flaps}, law {law}: ' + (f"lets go at {r['off']:.0f} s" if r['off'] else ' '.join(f'{max(w) - min(w):.2f}' for w in swings)))
    print('\nGate 5: no power left')
    told('VS 1,000 ft/min, 8,000 ft, 60 kt', kt=60, start=70, vs=5.08, sigma=.786, power=.80, seconds=300)
    for weight, kg in WEIGHTS:
        for flaps, power in ((0, .30), (1, .30), (2, .33), (3, .35)):
            for air in (0, LIGHT):
                told(f"{kg}, flaps {flaps}, throttle to {power}{'' if air else ', still'}", turbulence=air, kt=60, start=65, power=power, flaps=flaps, weight=weight, seconds=300)
    print('\nThe speed at 10° in level flight, by the flaps: ' + '; '.join(kg + ' ' + ', '.join(f'{60 * math.sqrt(w * (s - z) / (LIMIT - z)):.1f}' for z, s, _ in FLAPS) + ' kt' for w, kg in WEIGHTS))
