"""Reads the two spins of figure 7.6 in NASA CR-168438 off the scan (docs/design/spins-cr168438.md). Needs numpy, Pillow and
poppler's pdfimages. The report is https://ntrs.nasa.gov/citations/19820009604; it isn't kept in the repository.

    python3 -I scripts/spins/read_cr168438.py REPORT.pdf > docs/design/spins-cr168438.tsv

The table goes to the output, what was worked out from it to the error stream. With a folder as a second argument, the scans go
there with the traces drawn over them, to be looked at.
"""
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image

# Each curve: which half of the page (turned so that time runs right), the rows of its scale's first and last tick there,
# their values, and the value its time axis is drawn at.
CURVES = {
    9: dict(q=('a', 310, 463, 100, -100, 0), KTAS_L=('a', 501, 732, 160, 40, 40), KTAS_R=('a', 771, 1003, 160, 40, 40),
            beta_L=('a', 1041, 1193, 20, -20, 0), beta_R=('a', 1231, 1386, 20, -20, 0), Hp=('a', 1616, 1997, 10000, 0, 0),
            p=('b', 72, 303, 300, -300, 0), r=('b', 342, 494, 200, -200, 0), An=('b', 533, 766, 5, -1, 0),
            alpha_L=('b', 803, 992, 80, -20, 0), alpha_R=('b', 1029, 1221, 80, -20, 0), rudder=('b', 1259, 1413, 20, -20, 0),
            elevator=('b', 1451, 1679, 30, -30, 0), aileron=('b', 1717, 1867, 20, -20, 0)),
    10: dict(q=('a', 281, 436, 100, -100, 0), KTAS_L=('a', 473, 705, 160, 40, 40), KTAS_R=('a', 744, 973, 160, 40, 40),
             beta_L=('a', 1010, 1162, 20, -20, 0), beta_R=('a', 1200, 1351, 20, -20, 0), Hp=('a', 1579, 1961, 10000, 0, 0),
             p=('b', 52, 282, 300, -300, 0), r=('b', 320, 473, 200, -200, 0), An=('b', 512, 743, 5, -1, 0),
             alpha_L=('b', 782, 970, 80, -20, 0), alpha_R=('b', 1008, 1197, 80, -20, 0), rudder=('b', 1236, 1384, 20, -20, 0),
             elevator=('b', 1420, 1648, 30, -30, 0), aileron=('b', 1686, 1837, 20, -20, 0)),
}
HALVES = {'a': (250, 350, 1600, 2450), 'b': (1550, 550, 3100, 2450)}
# How far over a curve's scale it may go before it's into the next panel, in rows.
ABOVE = dict(KTAS_L=60, KTAS_R=32, rudder=40, Hp=40)
END_S = {9: 14.0, 10: 22.0}
TURNS = {9: 2, 10: 3}  # as the figure says
# Where a label on the time axis covers a curve, the seconds bridged with a straight line. The roll rate is nothing after recovery.
COVERED = {9: (('p', 9.55, 14.1),), 10: (('p', 9.5, 10.2), ('p', 18.55, 22.1), ('q', 9.5, 10.25), ('q', 19.5, 20.25))}
TIPS_M = 11.0  # between the two booms: the wing's span, an assumption


def runs(column):
    """The first and last row of each stretch of ink."""
    edges = np.flatnonzero(np.diff(np.r_[0, column.astype(int), 0]))
    return [(a, b - 1) for a, b in zip(edges[::2], edges[1::2])]


def tick(ink, x0, y):
    rows = np.flatnonzero(ink[y - 10:y + 11, int(x0) - 9:int(x0) - 4].mean(1) > .5)
    return y - 10 + rows.mean() if len(rows) else y


def trace(ink, spin, name):
    """Times, values, and the points on the page of one curve."""
    half, top, bottom, v_top, v_bottom, v_axis = CURVES[spin][name]
    x0 = np.mean([x for x in range(120, 360) if ink[top:bottom, x].mean() > .8])
    first, last = tick(ink, x0, top), tick(ink, x0, bottom)
    per_unit = (first - last) / (v_top - v_bottom)
    at_axis = first + (v_axis - v_top) * per_unit
    near = int(x0) + (1145 if half == 'a' else 1174)
    end = [x for x in range(near - 14, near + 15) if ink[int(at_axis) - 14:int(at_axis) + 10, x].mean() > .65]
    x30 = np.mean(end) if end else near
    per_s = (x30 - x0) / 30
    # The time axis as it's drawn: its middle in every column where it's alone, straight across the gaps.
    xs, ys, y = [], [], at_axis
    for x in range(int(x0) + 6, int(x30) - 10):
        alone = [(a + b) / 2 for a, b in runs(ink[:, x]) if b - a <= 8 and abs((a + b) / 2 - y) < 4]
        if len(alone) == 1:
            xs.append(x)
            ys.append(alone[0])
            y = .9 * y + .1 * alone[0]
    ys = [np.median(ys[max(0, i - 12):i + 13]) for i in range(len(ys))]
    axis = lambda x: float(np.interp(x, xs, ys))
    points, before = [], axis(x0 + 13) if name in ('p', 'q', 'r') else None
    speed = name.startswith('K')
    for x in range(int(x0) + 13, int(x0 + per_s * (END_S[spin] + .1))):
        zero = axis(x)
        # A curve this near the axis can't be told from it, nor from the tick there is each second.
        apart = 9 if abs(((x - x0) / per_s + .5) % 1 - .5) * per_s < 8 else 5.5
        found = []
        for a, b in runs(ink[:, x]):
            if b < top - ABOVE.get(name, 0) or a > bottom - 4 or b - a > 140 or (name == 'q' and a > zero + 16):
                continue
            if a <= zero + 3 and b >= zero - 3:
                found += [a + 3.5] * int(zero - a > apart) + [b - 3.5] * int(b - zero > apart)
            elif abs((a + b) / 2 - zero) > apart:
                found.append((a + b) / 2)
        if speed:
            found = [y for y in found if y < zero - 20]
        if not found:
            if speed:
                continue
            y = zero
        else:
            y = found[-1] if before is None else min(found, key=lambda y: abs(y - before))
        if before is not None and abs(y - before) > 30 and name in ('beta_L', 'beta_R', 'alpha_L', 'alpha_R', 'p', 'q', 'r'):
            continue
        before = y
        points.append((x, y, zero))
    return ([(x - x0) / per_s for x, _, _ in points], [v_axis + (y - zero) / per_unit for _, y, zero in points], points)


def main(report, drawn=None):
    with tempfile.TemporaryDirectory() as folder:
        subprocess.run(['pdfimages', '-f', '121', '-l', '122', '-png', report, folder + '/f'], check=True)
        pages = {s: Image.open(f'{folder}/f-00{i}.png').convert('L').rotate(-90, expand=True) for i, s in enumerate((9, 10))}
    names = ['KTAS_L', 'KTAS_R', 'alpha_L', 'alpha_R', 'beta_L', 'beta_R', 'p', 'q', 'r', 'An', 'Hp', 'rudder', 'elevator', 'aileron']
    digits = dict(An=1, Hp=0)
    print('\t'.join(['spin', 's'] + names))
    for spin, page in pages.items():
        halves = {h: page.crop(box) for h, box in HALVES.items()}
        ink = {h: np.array(i) < 128 for h, i in halves.items()}
        over = {h: i.convert('RGB') for h, i in halves.items()}
        t = np.arange(0, END_S[spin], .02)
        f = {}
        for name in names:
            half = CURVES[spin][name][0]
            at, values, points = trace(ink[half], spin, name)
            at, values = np.array(at), np.array(values)
            f[name] = np.interp(t, at, values)
            for label, a, b in COVERED[spin]:
                if label == name:
                    keep = (at < a) | (at > b)
                    f[name] = np.interp(t, at[keep], values[keep])
            for x, y, _ in points:
                over[half].putpixel((x, int(round(y))), (255, 0, 0))
        if drawn:
            for h, i in over.items():
                i.save(f'{drawn}/spin{spin}-{h}.png')
        for label, a, b in COVERED[spin]:
            if label == 'p' and b > END_S[spin]:
                f['p'] = np.where(t < a, f['p'], 0)
        for s in np.arange(0, END_S[spin] + .01, .5):
            row = [f'{np.interp(s, t, f[n]) + 0.:.{digits.get(n, 1)}f}' for n in names]
            print('\t'.join([str(spin), f'{s:.1f}'] + [v.replace('-0.0', '0.0') if float(v) == 0 else v for v in row]))

        say = lambda *words: print(*words, file=sys.stderr)
        rad = np.pi / 180
        started = t[np.argmax(f['rudder'] > 14)]
        out = t[(t > started + 3) & (f['rudder'] < 26)][0]
        rate = np.sqrt(f['p'] ** 2 + f['q'] ** 2 + f['r'] ** 2)
        turned = np.cumsum(np.where(t >= started, rate, 0)) * .02
        total = np.interp(out, t, turned)
        say(f'spin {spin}: rudder half in at {started:.2f} s, starts out at {out:.2f}; turned {total:.0f} deg by then')
        # What the two tips' own speeds say the rates are.
        u = {s: f['KTAS_' + s] * .514444 * np.cos(f['alpha_' + s] * rad) * np.cos(f['beta_' + s] * rad) for s in 'LR'}
        w = {s: f['KTAS_' + s] * .514444 * np.sin(f['alpha_' + s] * rad) * np.cos(f['beta_' + s] * rad) for s in 'LR'}
        p, r = (w['R'] - w['L']) / TIPS_M / rad, (u['L'] - u['R']) / TIPS_M / rad
        late = (t > out - 2) & (t < out)
        say(f"  last 2 s: roll by the tips / plotted {p[late].mean() / f['p'][late].mean():.2f},"
            f" yaw {r[late].mean() / f['r'][late].mean():.2f};"
            f" beta {f['beta_L'][late].mean():.1f} and {f['beta_R'][late].mean():.1f},"
            f" mean alpha {(f['alpha_L'] + f['alpha_R'])[late].mean() / 2:.1f}")
        for turn in range(1, TURNS[spin] + 1):
            s = t[np.argmax(turned >= total * turn / TURNS[spin] - 1e-6)]
            say(f'  turn {turn} ends at {s:.2f} s: ' + ', '.join(f'{n} {np.interp(s, t, f[n]):.1f}' for n in names[:10]))


main(*sys.argv[1:])
