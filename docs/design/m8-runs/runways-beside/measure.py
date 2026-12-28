"""Is there a paved strip along a line? For each distance to the side, how alike along the line the ground there differs from the ground 35 to 60 m either side of it."""
import json, math, os, sys
import numpy as np
from scipy.ndimage import map_coordinates
sys.path.insert(0, '/tmp/claude-0/s/850839146423/scratchpad/side'); from s2 import utm
S = '/tmp/claude-0/s/850839146423/scratchpad/side/'
src = {o[0]: o for o in json.load(open(S + 'list.json'))}
def profile(img, a, b, reach=60, half=12.0):
    """a, b in pixels of 10 m. Returns distances (m, to the right of a to b) and the score at each."""
    a, b = np.array(a, float), np.array(b, float); L = np.hypot(*(b - a)); u = (b - a) / L; n = np.array([-u[1], u[0]])
    s = np.arange(0.12 * L, 0.88 * L, 1.0); x = np.arange(-reach - 65, reach + 66, 2.5) / 10
    P = a[None, None] + s[None, :, None] * u + x[:, None, None] * n
    M = np.stack([map_coordinates(img[..., c].astype(float), [P[..., 1] - .5, P[..., 0] - .5], order=1, mode='nearest') for c in range(3)], -1)
    d = np.arange(-reach, reach + 1, 2.5); xm = x * 10; out = []
    for v in d:
        r = np.abs(xm - v); inn = M[r <= half].mean(0); fl = [M[(xm - v >= lo) & (xm - v <= hi)].mean(0) for lo, hi in ((-60, -35), (35, 60))]
        c = np.stack([inn - f for f in fl]); med = np.median(c, 1); mad = 1.4826 * np.median(np.abs(c - med[:, None]), 1)
        t = med / (mad + 2.0)  # by side and band
        out.append(max(np.sign(t[0, k]) * np.sign(t[1, k]) * min(abs(t[0, k]), abs(t[1, k])) for k in range(3)))
    return d, np.array(out)
def side(p, a, b):
    L = math.hypot(b[0] - a[0], b[1] - a[1]); return ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) / L * 10
if __name__ == '__main__':
    rows = []
    for c, o in src.items():
        f = S + f'osm/a_{c}.json'
        if not (os.path.exists(f) and os.path.exists(S + f's2/{c}.npz')): continue
        m = json.load(open(S + f's2/{c}.json')); img = np.load(S + f's2/{c}.npz')['img']
        P = lambda la, lo: (lambda x, y: ((x - m['x0']) / m['px'], (m['y0'] - y) / m['px']))(*utm(la, lo, m['zone'], m['north']))
        a, b = P(o[5], o[6]), P(o[7], o[8]); best = None
        for e in json.load(open(f))['elements']:
            if e['tags']['aeroway'] != 'runway' or e['tags'].get('area') == 'yes' or len(e['geometry']) < 2: continue
            g = [P(q['lat'], q['lon']) for q in e['geometry']]; i, j = g[0], g[-1]
            if math.dist(i, j) * 10 < 300: continue
            turn = abs((math.degrees(math.atan2(j[1] - i[1], j[0] - i[0]) - math.atan2(b[1] - a[1], b[0] - a[0])) + 90) % 180 - 90)
            if turn > 12: continue
            if math.dist(i, a) > math.dist(j, a): i, j = j, i
            off = side(((i[0] + j[0]) / 2, (i[1] + j[1]) / 2), a, b); mid = side(((a[0] + b[0]) / 2, (a[1] + b[1]) / 2), i, j)
            if best is None or abs(off) < abs(best[0]): best = (off, i, j, e['tags'], turn)
        def peak(i, j, near):
            d, t = profile(img, i, j); k = np.abs(d) <= near; q = np.where(k)[0][np.argmax(t[k])]; return t[np.abs(d).argmin()], d[q], t[q]
        r = [c, o[1], round(o[2]), *(np.round(peak(a, b, 40), 1))]
        r += [round(best[0]), round(best[4], 1), *(np.round(peak(best[1], best[2], 40), 1)), best[3].get('ref')] if best else [None]
        rows.append(r)
    print('code band apart | ours: score on it, best within 40 m at, score | OSM: to the side, turn | score on it, best at, score | ref')
    for r in rows: print(*r)
