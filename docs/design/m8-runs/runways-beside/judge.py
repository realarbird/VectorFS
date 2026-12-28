"""Rules 3 to 5 of docs/design/m8-runways-beside.md on the runways to be looked at (first.json), with the middle value of several clear
days' pictures. Writes judged.tsv: code, number, metres to the side, turn, days, the measure on theirs, its least third, the measure on
ours, the verdict. Rule 5's taxiways aren't here: "a strip at ours too" is what they'd settle."""
import json, math, os, sys, collections
import numpy as np
from scipy.ndimage import map_coordinates
S = 'SIDE/'
sys.path.insert(0, S); from s2 import utm

def profile(img, a, b, lo, hi, reach=20, half=12.0):
    """measure.py's, along the line from lo to hi of its length."""
    a, b = np.array(a, float), np.array(b, float); L = np.hypot(*(b - a)); u = (b - a) / L; n = np.array([-u[1], u[0]])
    s = np.arange(lo * L, hi * L, 1.0); x = np.arange(-reach - 65, reach + 66, 2.5) / 10
    P = a[None, None] + s[None, :, None] * u + x[:, None, None] * n
    M = np.stack([map_coordinates(img[..., c], [P[..., 1] - .5, P[..., 0] - .5], order=1, mode='nearest') for c in range(3)], -1)
    d = np.arange(-reach, reach + 1, 2.5); xm = x * 10; out = []
    for v in d:
        inn = M[np.abs(xm - v) <= half].mean(0); fl = [M[(xm - v >= p) & (xm - v <= q)].mean(0) for p, q in ((-60, -35), (35, 60))]
        c = np.stack([inn - f for f in fl]); med = np.median(c, 1); mad = 1.4826 * np.median(np.abs(c - med[:, None]), 1); t = med / (mad + 2.0)
        out.append(max(np.sign(t[0, k]) * np.sign(t[1, k]) * min(abs(t[0, k]), abs(t[1, k])) for k in range(3)))
    return d, np.array(out)
def best(img, a, b, near, lo=.12, hi=.88):
    d, t = profile(img, a, b, lo, hi); return float(t[np.abs(d) <= near].max())
def judge(img, ours, theirs):
    t = best(img, *theirs, 15); thirds = min(best(img, *theirs, 15, k / 3, (k + 1) / 3) for k in range(3)); o = best(img, *ours, 7.5)
    why = 'no strip at theirs' if t < .8 else 'not on every third of theirs' if thirds < .4 else 'a strip at ours too' if o > t / 2 else 'moves'
    return t, thirds, o, why
if __name__ == '__main__':
    way = {}
    for l in open(S + 'overture/extract.tsv'):
        f = l.split('\t'); way[f[0]] = [int(v) / 1e7 for v in f[1:5]]
    n = collections.Counter(); out = open(S + 'judged.tsv', 'w')
    for k, num, a, b, c, d, w, side, turn, w_id in json.load(open(S + 'first.json')):
        name = S + 'days/%s_%s' % (k, num.replace('/', '-'))
        if not os.path.exists(name + '.json'): continue
        m = json.load(open(name + '.json'))
        if len(m) < 3: n['under three clear days'] += 1; print(k, num, side, turn, len(m), '', '', '', 'under three clear days', sep='\t', file=out); continue
        img = np.median(np.load(name + '.npz')['img'], 0).astype(float); g = m[0]
        P = lambda la, lo: (lambda x, y: ((x - g['x0']) / g['px'], (g['y0'] - y) / g['px']))(*utm(la, lo, g['zone'], g['north']))
        q = way[w_id]; i, j = P(*q[:2]), P(*q[2:]); p, r = P(a, b), P(c, d)
        if math.dist(i, p) > math.dist(j, p): i, j = j, i
        t, th, o, why = judge(img, (p, r), (i, j)); n[why] += 1
        print(k, num, side, turn, len(m), '%.2f' % t, '%.2f' % th, '%.2f' % o, why, sep='\t', file=out)
    print(sum(n.values()), dict(n))
