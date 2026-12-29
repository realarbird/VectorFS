"""Every runway of ours, moved or left, with the reason: rules 1 to 5 from count.tsv, first.py and judged.tsv, and here rule 6 and the
airport's runways judged together. What rule 6 needs the ground for (the slope where the heights are the ground's) isn't in it yet.
Writes moved.tsv (code, number, the new ends in 1e-7 degrees, metres to the side, turn, new length over ours, the way) and left.tsv."""
import sys, json, math, collections, zlib, struct
R = 'REPO/'; W = 'WORK/'; S = W + 'side/'
sys.path.insert(0, R + 'scripts/airports'); import reference as ref
exec(open(S + 'first.py').read().split('rw={}')[0])         # air, public(), SIX
rw = {}
for l in open(W + 'table.tsv'):
    f = l.rstrip('\n').split('\t'); rw[f[0], f[1]] = f
way = {}
for l in open(S + 'overture/extract.tsv'):
    f = l.split('\t'); way[f[0]] = [int(v) / 1e7 for v in f[1:5]]
count = {tuple(f[:2]): f for f in (l.rstrip('\n').split('\t') for l in open(S + 'count.tsv'))}
judged = {tuple(f[:2]): f for f in (l.rstrip('\n').split('\t') for l in open(S + 'judged.tsv'))}
wmm = ref.load_wmm(W + 'src/wmm/WMM2025.COF') if __import__('os').path.exists(W + 'src/wmm/WMM2025.COF') else None
if wmm is None: import glob; wmm = ref.load_wmm(glob.glob(W + 'src/wmm/**/WMM*.COF', recursive=True)[0])
class Row(dict): pass
def row(k, p, q):
    f = rw[k]; n, e = ref.vector(p, q); return dict(k=k, p=p, q=q, L=math.hypot(n, e), H=math.degrees(math.atan2(e, n)) % 360, width=int(f[8]) / 10)
now = {k: row(k, (int(f[2]) / 1e7, int(f[3]) / 1e7), (int(f[4]) / 1e7, int(f[5]) / 1e7)) for k, f in rw.items()}
why, new = {}, {}
# Looked at, and not certain: it stays (the lead, 29 December). 72TA: by the FAA's record the ends are the owner's own, of 2017, and the
# runway is concrete, as the apron is that ours runs along. OpenStreetMap's is an asphalt strip.
LOOKED = {('72TA', '18/36')}
# What the ground says at the new places (ground6.py), by the table maker's rules for heights and slope.
GROUND = {tuple(f[:2]): f[2] for f in (l.rstrip('\n').split('\t') for l in open(S + 'ground6-out.tsv'))} if __import__('os').path.exists(S + 'ground6-out.tsv') else {}
for k, f in rw.items():
    c = count[k]
    if c[2] != 'off to the side': why[k] = c[2]; continue
    if k[0] in SIX: why[k] = 'one of the six'; continue
    if public(k[0]): why[k] = 'public, by the FAA'; continue
    if f[11] not in ('Asphalt', 'Concrete'): why[k] = 'not hard'; continue
    if now[k]['L'] < 700: why[k] = 'under 700 m'; continue
    if k not in judged: why[k] = 'no picture'; continue
    if judged[k][8] != 'moves': why[k] = judged[k][8]; continue
    if k in LOOKED: why[k] = 'looked at and not certain'; continue
    if k in GROUND: why[k] = 'rule 6: ' + GROUND[k]; continue
    q = way[c[7]]; a, b = (q[0], q[1]), (q[2], q[3])
    if ref.distance(a, now[k]['p']) > ref.distance(b, now[k]['p']): a, b = b, a
    n = row(k, a, b); m = ((a[0] + b[0]) / 2, ref.wrap(a[1] + ref.wrap(b[1] - a[1]) / 2)); shifted = [int(f[9]) / 10, int(f[10]) / 10]
    num = int(k[1][:2]) if k[1][:2].isdigit() else int(k[1][:1]) if k[1][:1].isdigit() else None
    at = (int(air[k[0]][9]) / 1e7, int(air[k[0]][10]) / 1e7); z = [int(f[6]) / 10, int(f[7]) / 10]
    if num and min(ref.apart(n['H'], num * 10), ref.apart(n['H'] - ref.declination(wmm, *m, ref.YEAR), num * 10)) > 25: why[k] = 'rule 6: its number'
    elif not 150 <= n['L'] <= 5600: why[k] = 'rule 6: its length'
    elif max(shifted) >= .5 * n['L']: why[k] = 'rule 6: a displaced threshold past its middle'
    elif abs(n['L'] / now[k]['L'] - 1) > .1 and n['L'] - sum(shifted) < 150: why[k] = "rule 6: what's left between its thresholds"
    elif ref.distance(at, m) > 10000: why[k] = 'rule 6: over 10 km from its airport'
    elif not int(f[13]) & 1 and abs(z[1] - z[0]) / n['L'] > .05: why[k] = 'rule 6: its slope'
    else: new[k] = n
# --- the airport's runways together, and another runway's strip ---------------------------------------
def local(r, pts):
    h = math.radians(r['H']); return [(n * math.cos(h) + e * math.sin(h), e * math.cos(h) - n * math.sin(h)) for n, e in (ref.vector(r['p'], x) for x in pts)]
def crosses(r, t):
    (x1, y1), (x2, y2) = local(r, (t['p'], t['q']))
    if (y1 > 0) == (y2 > 0): return False
    x = x1 + (x2 - x1) * y1 / (y1 - y2); return 0 <= x <= r['L']
def same(r, t):
    if min(ref.apart(r['H'], t['H']), ref.apart(r['H'], t['H'] + 180)) > 5: return False
    l = local(r, (t['p'], t['q'])); lo, hi = sorted(x for x, _ in l)
    return min(hi, r['L']) - max(lo, 0) > .5 * min(r['L'], t['L']) and max(abs(y) for _, y in l) < max(15, r['width'] / 2)
cell = collections.defaultdict(list)
for k, r in now.items(): cell[math.floor(r['p'][0] * 20), math.floor(r['p'][1] * 20)].append(k)
def near(k):
    r = now[k]; i, j = math.floor(r['p'][0] * 20), math.floor(r['p'][1] * 20)
    return [t for di in (-1, 0, 1) for dj in (-2, -1, 0, 1, 2) for t in cell.get((i + di, j + dj), ()) if t != k]
again = True
while again:
    again = False
    for k in sorted(new):
        for t in near(k):
            o = new.get(t, now[t])
            if same(new[k], o) or same(o, new[k]): bad = "rule 6: another runway's strip"
            elif t not in new and crosses(new[k], o) and not crosses(now[k], now[t]): bad = 'it would lie across one that stays'
            else: continue
            why[k] = bad; del new[k]; again = True; break
n = collections.Counter(why.values()); assert len(why) + len(new) == len(rw), (len(why), len(new), len(rw))
print(len(rw), 'runways:', len(new), 'move, at', len({k[0] for k in new}), 'airports;', len(why), 'stay')
for w, c in n.most_common(): print('%6d  %s' % (c, w))
band = lambda k: (lambda s: 'turned only' if s < 15 else '15 to 30 m' if s < 30 else '30 to 50 m' if s < 50 else '50 to 100 m' if s < 100 else '100 to 300 m' if s < 300 else 'over 300 m')(abs(float(count[k][4])))
print('moved, by how far:', dict(collections.Counter(band(k) for k in new)))
print('a strip on ours too, by how far:', dict(collections.Counter(band(k) for k, w in why.items() if w == 'a strip at ours too')))
print('off airports of the count that keep a runway to the side:', len({k[0] for k, w in why.items() if count[k][2] == 'off to the side'} - {k[0] for k in new}))
with open(S + 'moved.tsv', 'w') as o:
    for k in sorted(new): r = new[k]; print(*k, *(round(v * 1e7) for v in (*r['p'], *r['q'])), count[k][4], count[k][5], '%.3f' % (r['L'] / now[k]['L']), count[k][7], sep='\t', file=o)
with open(S + 'left.tsv', 'w') as o:
    for k in sorted(why): print(*k, why[k], count[k][4], count[k][5], sep='\t', file=o)
raw = b''.join(k[0].encode() + b'\0' + k[1].encode() + b'\0' + struct.pack('<4i', *(round(a * 1e7) - round(b * 1e7) for a, b in zip((*new[k]['p'], *new[k]['q']), (*now[k]['p'], *now[k]['q'])))) for k in sorted(new))
print('a file of the moves:', len(raw), 'bytes,', len(zlib.compress(raw, 9)), 'packed')
