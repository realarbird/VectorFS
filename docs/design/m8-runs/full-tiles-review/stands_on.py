"""Claude2 review of 4c498fc8: which drawn parts of a full tile would hang, by their real outlines, with the lead's
"stands on" (the upper box's middle in the lower box), with it carried down a stack, and without it.

stands_on.py <folder with mvt.py> <folder of x-y.pbf>. As by_height.py: triangles are 3n+2h-2 a part against 122,880,
so it is close to the build and not the same. A drawn part hangs if it starts over 1 m up, the map has a part under it
that reaches to within 1 m of its start and covers some of it, and every such part is left out. Half hanging: what is
left under it covers less than half of what the map has there."""
import sys, math
sys.path.insert(0, sys.argv[1]); import mvt
T = ['6069-9298','6069-9297','6068-9298','6070-9297','6068-9297','14551-6458','14551-6457','14355-6499','14356-6499','2805-6547','4832-6162']
CAP = 131072 - 8192

def inside(q, x, y):
    odd = False
    for r in q['rings']:
        for (ax, ay), (bx, by) in zip(r, r[1:] + r[:1]):
            if (ay > y) != (by > y) and x < (bx - ax) * (y - ay) / (by - ay) + ax: odd = not odd
    return odd

def points(p):
    x0, y0, x1, y1 = p['b']; n = 7
    return [(x, y) for i in range(n) for j in range(n)
            for x, y in [(x0 + (i + .5) * (x1 - x0) / n, y0 + (j + .5) * (y1 - y0) / n)] if inside(p, x, y)]

total = {}
for t in T:
    x, y = map(int, t.split('-')); lat = math.atan(math.sinh(math.pi * (1 - 2 * (y + .5) / 16384))); m = 40075016.686 * math.cos(lat) / 16384
    P = []
    for f, ty, g, rs in dict(mvt.layers(mvt.load(f'{sys.argv[2]}/{t}.pbf'))).get('building', []):
        if g.get('hide_3d'): continue
        cur = None
        for r in rs:
            a = sum(r[i-1][0] * r[i][1] - r[i][0] * r[i-1][1] for i in range(len(r))) / 2 * m * m
            r = [(p[0] * m, p[1] * m) for p in r]
            if a > 0:
                h = g.get('render_height') or 0; h = h if h > 0 else min(24, max(4, 3 + .18 * a ** .5))
                xs, ys = zip(*r)
                cur = dict(a=a, h=h, lo=g.get('render_min_height') or 0, n=len(r), c=0, b=(min(xs), min(ys), max(xs), max(ys)), rings=[r], i=len(P)); P.append(cur)
            elif cur: cur['a'] += a; cur['n'] += len(r); cur['c'] += 1; cur['rings'].append(r)
    for p in P: p['t'] = 3 * p['n'] + 2 * p['c'] - 2; p['own'] = p['a'] * p['h']
    raised = [p for p in P if p['lo'] > 0]
    def ranks(way):
        size = [p['own'] for p in P]
        for top in sorted(raised, key=lambda p: -p['lo']) if way == 'carried down' else raised if way == 'one step' else []:
            cx, cy = (top['b'][0] + top['b'][2]) / 2, (top['b'][1] + top['b'][3]) / 2
            by = size[top['i']] if way == 'carried down' else top['own']
            for q in P:
                if q['lo'] < top['lo'] and q['b'][0] <= cx <= q['b'][2] and q['b'][1] <= cy <= q['b'][3]: size[q['i']] = max(size[q['i']], by)
        return size
    under = {}
    for p in raised:
        if p['lo'] <= 1: continue
        near = [q for q in P if q is not p and q['lo'] < p['lo'] and q['h'] >= p['lo'] - 1 and q['b'][0] <= p['b'][2] and q['b'][2] >= p['b'][0] and q['b'][1] <= p['b'][3] and q['b'][3] >= p['b'][1]]
        held = [(q, {k for k, (a, b) in enumerate(points(p)) if inside(q, a, b)}) for q in near]
        held = [(q, k) for q, k in held if k]
        if held: under[p['i']] = held
    said = []
    for way in ('none', 'one step', 'carried down'):
        size = ranks(way); over = sum(p['t'] for p in P) - CAP; gone = set()
        for p in sorted(P, key=lambda p: (size[p['i']], -p['lo'], -p['i'])):
            if over <= 0: break
            gone.add(p['i']); over -= p['t']
        hang = half = 0
        for i, held in under.items():
            if i in gone: continue
            left = set().union(*[k for q, k in held if q['i'] not in gone]) if any(q['i'] not in gone for q, _ in held) else set()
            whole = set().union(*[k for _, k in held])
            hang += not left; half += bool(left) and len(left) * 2 < len(whole)
        said.append(f'{way}: {hang} hang, {half} half')
        a, b = total.get(way, (0, 0)); total[way] = (a + hang, b + half)
    print(f'{t}: {len(P)} parts, {len(raised)} start above the ground, {len(under)} with something under them | ' + ' | '.join(said), flush=True)
print('all:', total)
