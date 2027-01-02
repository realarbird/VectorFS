"""The engine weakens with SPD on, on paper: law 3 as it's built beside the plan of docs/design/m8-autopilot-earlier-guard.md.

The airplane is ../slow-speed-hold/paper.py's, and its autopilot's holds are written out again here as
crates/vfs-sim/src/autopilot.rs has law 3 on 791a2021. Run: python3 paper.py > paper.txt (about seven minutes on three cores)."""
import importlib.util
import math
import os
from multiprocessing import Pool

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location('slow', os.path.join(HERE, '../slow-speed-hold/paper.py'))
slow = importlib.util.module_from_spec(spec)
spec.loader.exec_module(slow)
FLAPS, STALLS, LIGHT, SEEDS, G, KT, DEG, FT, DT = slow.FLAPS, slow.STALLS, slow.LIGHT, slow.SEEDS, slow.G, slow.KT, slow.DEG, slow.FT, slow.DT
between, clamp, older_air = slow.between, slow.clamp, slow.older_air
LIMIT, FLOOR, CAP = 10.0, 60.0, 68.0
# The least angle at which a flight let go for its stall reading in light turbulence, by the flaps' stop.
GUST = (13.4, 12.3, 10.9, 9.5)
# What a dead propeller turns for each knot of true airspeed, rpm.
WINDMILL = 14.17


class Plan:
    """SPD's added throttle: `a_degree` of the smoothed angle past the limit, which comes back by `back` a second."""

    def __init__(self, a_degree=0.0, over=1.0, back=0.1, line=None):
        self.a_degree, self.over, self.back, self.line = a_degree, over, back, line


BUILT, PLAN = Plan(), Plan(0.2)


def fly(kt, plan=BUILT, start=65.0, flaps=0, seconds=120, air=None, sigma=.943, weight=1.0, share=1.0, vs=None, bank=0.0, weak_at=0.0, again_at=1e9, still_from=1e9):
    zero, sixty, table = FLAPS[flaps]
    rough = air or (lambda t: (0.0, 0.0))
    air = lambda t: tuple(w * clamp((still_from - t) / 2, 0, 1) for w in rough(t))
    tas = 1 / math.sqrt(sigma)
    v, climb, height = start * KT * tas, 0.0, 0.0
    pitch = kept = (zero + (sixty - zero) * weight / (start / 60) ** 2) * DEG
    less = (1 - weight) * .55  # a lighter airplane flies level with less: 0.06 at 1,027 kg, as flown
    trim = engine = between(table, start) - less
    integral, wanted_slowest, along, ceiling, suction = 0.0, None, air(0)[0], None, 5.0
    smooth = added = lit_for = dark_for = 0.0
    was_throttle, lit = trim, False
    out = dict(off=None, gyros=False, angle=0.0, slowest=99.0, fastest=0.0, low=0.0, low100=None, begins=None, work=0.0, work_late=0.0, lit=None, out=0, moves=0.0, rows=[])
    for tick in range(int(seconds / DT)):
        t = tick * DT
        was, (along, down) = along, air(t)
        ias, low = v / tas, -height / FT
        angle = (pitch - climb - down / v) / DEG
        out['angle'], out['slowest'], out['fastest'] = max(out['angle'], angle), min(out['slowest'], ias / KT), max(out['fastest'], ias / KT)
        out['low'] = max(out['low'], low)
        if low > 100 and out['low100'] is None:
            out['low100'] = t
        if share == 0:
            # The gyros' suction, inHg: 5 at 1,700 rpm, and what there is goes in 5 s.
            suction += (5 * WINDMILL * v / KT / 1700 - suction) * DT / 5
            out['gyros'] = suction < 2.5
        if angle > STALLS[flaps] or ias < 26 or out['gyros']:
            out['off'] = t
            break
        past = angle - min(LIMIT, zero + max(0, angle - zero) * (ias / (FLOOR * KT)) ** 2)
        now = max(FLOOR * KT, ias * math.sqrt(max(0, angle - zero) / (LIMIT - zero)))
        wanted_slowest = now if wanted_slowest is None else wanted_slowest + (now - wanted_slowest) * DT / 2
        asked = max(kt * KT, min(wanted_slowest, CAP * KT))
        wanted = clamp(low * FT * .045, -4, 4) if vs is None else clamp(vs, -5, 5)
        climbs = wanted > 0
        if climbs:
            wanted = clamp(wanted + .6 * min(0, ias - asked), -2, wanted)
        error = asked - ias
        after = clamp(integral + error * DT, -1 / .012, 1 / .012)
        raw = .07 * error + .012 * after + trim
        throttle = clamp(raw, 0, 1)
        if raw == throttle or (error > 0) != (raw > throttle):
            integral = after
        smooth = max(0, smooth + (past - smooth) * DT / plan.over)
        if plan.a_degree:
            # The plan: what the wing asks for, or all of it while the guard holds the nose.
            asks = 1 - throttle if ceiling is not None else plan.a_degree * smooth
            added = min(max(asks, added - plan.back * DT, 0), 1 - throttle)
            throttle = min(1, throttle + added)
        out['moves'] += abs(throttle - was_throttle) if tick % 120 == 0 else 0
        was_throttle = throttle if tick % 120 == 0 else was_throttle
        spent = throttle >= 1
        aimed = math.atan2(wanted, max(25, v)) + kept
        # `Ceiling::over`. `line` is the other way: the guard at a line of its own, whatever the throttle.
        deep = spent or plan.line is not None and smooth > plan.line
        holds, most, a = deep and past > 0, 15 * DEG, min(aimed, 15 * DEG)
        last = ceiling if ceiling is not None else a + past * DEG if holds else None
        if last is not None:
            rate = -past * DEG / 4
            last += DT * (rate if deep or plan.line is not None and smooth > 0 else max(rate, .5 * DEG))
            most = last - past * DEG
            ceiling = last if most < a else a + past * DEG if holds else None
        if spent and past > 0:
            out['begins'] = t if out['begins'] is None else out['begins']
            out['work'] += DT
            out['work_late'] += DT if t > 10 else 0
        most = clamp(most, -10 * DEG, 15 * DEG)
        short = math.atan2(wanted, max(25, v)) - climb
        if not (short > 0 and aimed >= most):
            kept = clamp(kept + short * DT / 5, -10 * DEG, 15 * DEG)
        # LOW SPD, as it is.
        gives_up = climbs and spent and past > -.5
        lit_for = lit_for + DT if wanted_slowest > (kt + .5) * KT or gives_up else 0
        dark_for = 0 if wanted_slowest > (kt + .2) * KT or gives_up else dark_for + DT
        if not lit and lit_for >= 2:
            lit, out['lit'] = True, t if out['lit'] is None else out['lit']
        if lit and dark_for >= 10:
            lit, out['out'] = False, out['out'] + 1
        engine += (throttle - engine) * DT / .7
        if tick % 30 == 0:
            out['rows'].append((t, ias / KT, throttle, low))
        pitch += (clamp(aimed, -10 * DEG, most) - pitch) * DT / .3
        load = (ias / (60 * KT)) ** 2 * (angle - zero) / (sixty - zero) / weight
        drag = .55 * (62 * KT / ias) ** 2 * weight * (max(0, load) ** 2 - 1)
        power = engine * (share if weak_at <= t < again_at else 1.0)
        v += (1.93 * (power - between(table, ias / KT) + less) / weight - drag - G * math.sin(climb)) * DT + (along - was)
        climb += (load * math.cos(bank * DEG) - math.cos(climb)) * G / v * DT
        height += v * math.sin(climb) * DT
    out['ends_lit'], out['ends_low'] = lit, low
    return out


SHARE, WEIGHTS = (.30, .30, .33, .35), (1.0, .888)
EVERY = [(w, f) for w in WEIGHTS for f in range(4)]
ROUGH, ALL = [(s, LIGHT) for s in SEEDS], [(None, 0)] + [(s, LIGHT) for s in SEEDS]


def go(case):
    plan, kw, (seed, turbulence) = case
    return fly(plan=plan, air=older_air(turbulence, seed) if turbulence else None, **kw)


def good(r):
    """SPD's gate 7(c): lit before it's 100 ft low, and from there to the end."""
    return r['off'] is None and r['lit'] is not None and (r['low100'] is None or r['lit'] < r['low100']) and not r['out'] and r['ends_lit']


def told(pool, title, cases, plans=(('as built', BUILT), ('planned', PLAN))):
    print(f'\n{title}: {len(cases)} flights')
    both = []
    for name, plan in plans:
        flown = pool.map(go, [(plan, kw, air) for kw, air in cases], chunksize=2)
        both.append(flown)
        begins = [r['begins'] for r in flown if r['begins'] is not None]
        margins = [r['low100'] - r['lit'] for r in flown if r['lit'] is not None and r['low100'] is not None]
        print(f"  {name:9} {sum(r['off'] is not None for r in flown):2} let go, {sum(r['angle'] > GUST[kw.get('flaps', 0)] for r, (kw, _) in zip(flown, cases)):2} over the gusts' stall; "
              f"{min(r['slowest'] for r in flown):.1f} to {max(r['fastest'] for r in flown):.1f} kt, at most {max(r['low'] for r in flown):.0f} ft low, {max(abs(r['ends_low']) for r in flown):.0f} ft off at the end; "
              f"the guard has work in {len(begins)}" + (f", from {min(begins):.0f} to {max(begins):.0f} s on" if begins else '') + f", {max(r['work_late'] for r in flown):.0f} s at most after the first 10; "
              f"LOW SPD lit in {sum(r['lit'] is not None for r in flown)}, 7(c) not met in {sum(not good(r) for r in flown)}" + (f", {min(margins):.1f} s before 100 ft at the least" if margins else '') + f"; the throttle moves {sum(r['moves'] for r in flown) / sum(kw['seconds'] / 60 for kw, _ in cases):.1f} a minute")
    return both


def fresh():
    for line in open(os.path.join(HERE, 'fresh.tsv')).read().split('\n')[1:]:
        if line:
            c = line.split('\t')
            kw = dict(kt=float(c[11]), start=float(c[10]), flaps=int(c[3]), weight=float(c[1]) / 1157, share=float(c[8]), weak_at=float(c[9]), sigma=(1 - 6.8756e-6 * float(c[2])) ** 4.2559, seconds=300)
            kw.update(bank=25 if c[12] == 'turning' else 0, vs=float(c[12][3:]) * .00508 if c[12].startswith('VS') else None)
            yield kw, (int(c[13]), float(c[7]) / 12)


if __name__ == '__main__':
    with Pool(3) as pool:
        weak = [(dict(kt=60, start=70, vs=5.08, sigma=.786, share=.80, seconds=300), a) for a in ALL] + [(dict(kt=60, flaps=f, weight=w, share=SHARE[f], seconds=300), a) for w, f in EVERY for a in ALL]
        told(pool, "EG1 and EG2. The engine weakens as it's asked for 60 kt: gate 7(c)'s own", weak)
        told(pool, 'EG3. Level at 60, 65 and 75 kt as it weakens', [(dict(kt=k, start=k, flaps=f, weight=w, share=SHARE[f], seconds=120), a) for k in (60, 65, 75) for w, f in EVERY for a in ROUGH])
        told(pool, 'EG4. In a 25° bank', [(dict(kt=60, bank=25, flaps=f, weight=w, share=SHARE[f], seconds=300), a) for w, f in EVERY for a in ALL])
        cases = list(fresh())
        flown = told(pool, 'EG5. The sixty fresh ones', cases)
        for name, rows in zip(('as built', 'planned'), flown):
            print(f'    {name} lets go in', ', '.join(f"{i + 1} at {r['off']:.0f} s" for i, r in enumerate(rows) if r['off'] is not None))
        print('    the throttle is at its stop already as the engine weakens in', ', '.join(str(i + 1) for i, ((kw, _), r) in enumerate(zip(cases, flown[1])) if next((row[2] for row in r['rows'] if row[0] >= kw['weak_at']), 0) >= .999))
        healthy = [(dict(kt=k, start=75, flaps=f, weight=w, seconds=300), a) for w, f in EVERY for k in (58, 50) for a in ROUGH] + [(dict(kt=k, bank=25, flaps=f, seconds=300), a) for f in (0, 3) for k in (65, 50) for a in ROUGH]
        was, now = told(pool, "EG6. With the whole engine, SPD's gate 3", healthy)
        print(f"    in the same flight at most {max(b['low'] - a['low'] for a, b in zip(was, now)):.0f} ft lower than as built, and at most {max(a['slowest'] - b['slowest'] for a, b in zip(was, now)):.1f} kt slower")
        told(pool, 'EG6. With the whole engine to 60 kt, flaps out', [(dict(kt=60, start=s, flaps=f, weight=w, seconds=180), a) for s in (75, 65) for w in WEIGHTS for f in (1, 2, 3) for a in ALL])
        level = [(dict(kt=k, start=k, seconds=600), a) for k in (58, 60, 61, 61.5, 62) for a in ROUGH] + [(dict(kt=59, start=60, flaps=3, seconds=600), a) for a in ROUGH]
        told(pool, 'EG7. Slow with the whole engine for ten minutes', level)
        told(pool, 'EG8. The whole engine again after a minute', [(dict(kt=60, flaps=f, weight=w, share=SHARE[f], again_at=60, seconds=240), a) for w, f in EVERY for a in ALL])
        down = [(dict(kt=60, vs=-2.54, flaps=f, weight=w, seconds=180), a) for w, f in EVERY for a in ALL]
        sinks = lambda r: (r['ends_low'] - next(row[3] for row in r['rows'] if row[0] >= 60)) / 2
        flown = told(pool, 'EG14. Down at 500 ft/min with the whole engine', down)
        for name, rows in zip(('as built', 'planned'), flown):
            print(f"    {name}: sinks at {min(map(sinks, rows)):.0f} to {max(map(sinks, rows)):.0f} ft/min over the last two minutes, and the throttle is at {min(row[2] for r in rows for row in r['rows']):.2f} to {max(row[2] for r in rows for row in r['rows']):.2f}")
        print(f"    in the same flight the two are at most {max(abs(sinks(a) - sinks(b)) for a, b in zip(*flown)):.0f} ft/min apart")
        print("\nSPD's gate 4: a minute of light turbulence, then still. The swing of each 40 s after it, kt")
        for kt, flaps in ((58, 0), (60, 0), (62, 0), (58, 3)):
            for name, plan in (('as built', BUILT), ('planned', PLAN)):
                r = fly(kt, plan, flaps=flaps, start=60 if kt < 60 else kt, seconds=182, air=older_air(LIGHT, 172), still_from=62)
                swings = [[row[1] for row in r['rows'] if a <= row[0] < a + 40] for a in (62, 102, 142)]
                print(f'  {kt} kt, flaps {flaps}, {name}: ' + ' '.join(f'{max(w) - min(w):.2f}' for w in swings))
        dead = [(dict(kw, share=0, seconds=180), a) for kw, a in weak]
        for name, rows in zip(('as built', 'planned'), told(pool, 'Told: the engine stopped', dead)):
            off = [r for r in rows if r['off'] is not None]
            print(f"    {name}: {sum(r['gyros'] for r in off)} of the {len(off)} for the gyros' suction, after {min(r['off'] for r in off):.0f} to {max(r['off'] for r in off):.0f} s")
        print('\n\nHow strong, and the other way')
        rough = lambda cases, turbulence: [(kw, (seed, turbulence)) for kw, (seed, _) in cases if seed]
        for name, plan in (('As built', BUILT), ('0.15 a degree', Plan(.15)), ('0.2', PLAN), ('0.25', Plan(.25)), ('0.3', Plan(.3)), ('a guard of its own, 1.5° past the limit', Plan(line=1.5)), ('the same, 2.5°', Plan(line=2.5))):
            print(f'\n{name}', end='')
            for title, cases in (('EG1', weak), ('EG6', healthy), ('EG7', level), ('EG7 at 0.42', rough(level, .42)), ('EG7 at 0.5', rough(level, .5))):
                told(pool, title, cases, ((' ', plan),))
