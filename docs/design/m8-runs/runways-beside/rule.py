"""The plan's rule on the sample. A strip has to be there along the whole of OpenStreetMap's line, by thirds."""
import json, math, os, re, collections
from measure import *
ref = lambda r: tuple(sorted(re.findall(r'\d+[LRC]?', re.sub(r'\b0(\d)', r'\1', r or ''))))
table = [r.rstrip('\n').split('\t') for r in open(S + '../table.tsv')]
def on(img, i, j, near):
    d, t = profile(img, i, j); return t[np.abs(d) <= near].max()
def thirds(img, i, j, near):
    i, j = np.array(i), np.array(j); return min(on(img, i + (j - i) * k / 3, i + (j - i) * (k + 1) / 3, near) for k in range(3))
def judge(c, o, osm, img, P, others=()):
    a, b = P(o[5], o[6]), P(o[7], o[8]); L = math.dist(a, b) * 10
    W = next(float(r[8]) / 10 for r in table if r[0] == o[3] and r[1] == o[4])
    fits, taxi = [], []
    for e in osm:
        g = [P(q['lat'], q['lon']) for q in e['geometry']]
        if e['tags']['aeroway'] == 'taxiway': taxi.append(np.array(g)); continue
        if e['tags']['aeroway'] != 'runway' or e['tags'].get('area') == 'yes' or len(g) < 2: continue
        i, j = g[0], g[-1]; turn = math.degrees(math.atan2(j[1] - i[1], j[0] - i[0]) - math.atan2(b[1] - a[1], b[0] - a[0])) % 360
        if 90 < turn < 270: i, j = j, i
        turn = abs((turn + 90) % 180 - 90); l = math.dist(i, j) * 10
        mid = math.dist([(i[k] + j[k]) / 2 for k in (0, 1)], [(a[k] + b[k]) / 2 for k in (0, 1)]) * 10
        off = side([(i[k] + j[k]) / 2 for k in (0, 1)], a, b)
        if turn <= 10 and .55 <= l / L <= 1.6 and mid <= 1500: fits.append((i, j, off, ref(e['tags'].get('ref')), turn, l / L, mid))
    if len(fits) > 1:
        same = [x for x in fits if x[3] == ref(o[4])]
        if len(same) != 1: return 'stays: two fit'
        fits = same
    if not fits: return 'stays: none fits'
    x = fits[0]; ends = max(abs(np.dot(np.subtract(x[k], (a, b)[k]), np.subtract(b, a)) / math.dist(a, b)) * 10 for k in (0, 1))
    if abs(x[2]) <= max(15, W / 2) and x[4] < 2: return 'stays: near enough'
    theirs, all3, ours = on(img, x[0], x[1], 15), thirds(img, x[0], x[1], 15), on(img, a, b, 7.5)
    say = 'theirs %.1f, its poorest third %.1f, ours %.1f' % (theirs, all3, ours)
    if theirs < .8 or all3 < .4: return 'stays: no sure strip at theirs, ' + say
    if theirs >= 2 * ours: return 'MOVES: ' + say
    pts = np.array(a) + np.linspace(0, 1, 80)[:, None] * np.subtract(b, a)
    def close(p):
        for g in taxi:
            for k in range(len(g) - 1):
                v = g[k + 1] - g[k]; s = np.clip(np.dot(p - g[k], v) / max(1e-9, np.dot(v, v)), 0, 1)
                if np.hypot(*(p - g[k] - s * v)) * 10 <= 15: return True
        return False
    share = np.mean([close(p) for p in pts])
    return ('MOVES' if share >= .5 else 'stays: a strip at ours too') + ', a taxiway along %.0f%% of ours, ' % (100 * share) + say
if __name__ == '__main__':
    n = collections.Counter()
    for c, o in src.items():
        f = S + f'osm/a_{c}.json'
        if not (os.path.exists(f) and os.path.exists(S + f's2/{c}.npz')): continue
        m = json.load(open(S + f's2/{c}.json')); img = np.load(S + f's2/{c}.npz')['img']
        P = lambda la, lo: (lambda x, y: ((x - m['x0']) / m['px'], (m['y0'] - y) / m['px']))(*utm(la, lo, m['zone'], m['north']))
        w = judge(c, o, json.load(open(f))['elements'], img, P); n[o[1], w[:5]] += 1; print(c, o[1], round(o[2]), w)
    print(dict(n))
