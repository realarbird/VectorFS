"""Rule 6 at the new places: the table maker's own reading of the ground (scripts/airports/reference.py) and its rules for heights and
slope, for every runway in moved.tsv. Writes ground6-out.tsv, those that fail with the reason. The tiles are the ones the table was made
with, from elevation-tiles-prod."""
import sys, os, json, math, collections
R = 'REPO/'; W = 'WORK/'; S = W + 'side/'; T = S + 'tiles'
sys.path.insert(0, R + 'scripts/airports'); import reference as ref
os.makedirs(T, exist_ok=True); G = R + 'public/assets/geoid-egm96-15.pgm'
if __name__ == '__main__':
    rw = {tuple(l.split('\t')[:2]): l.rstrip('\n').split('\t') for l in open(W + 'table.tsv')}
    air = {l.split('\t')[0]: l.rstrip('\n').split('\t') for l in open(W + 'airports.tsv')}
    rows, airports = [], {}
    for l in open(S + 'moved.tsv'):
        f = l.rstrip('\n').split('\t'); k = (f[0], f[1]); o = rw[k]; est = int(o[13]) & 1
        p, q = (int(f[2]) / 1e7, int(f[3]) / 1e7), (int(f[4]) / 1e7, int(f[5]) / 1e7)
        a = air[k[0]]; airports[k[0]] = dict(field=int(a[11]) / 10 / ref.FT if a[11] else None)
        n, e = ref.vector(p, q)
        # estimated ones have no stated elevations, or ones that the ground had overruled: read again as none
        rows.append(dict(ident=k[0], ids=tuple(k[1].split('/')), p=p, q=q, L=math.hypot(n, e), H=math.degrees(math.atan2(e, n)) % 360,
                         elev=[None, None] if est else [int(o[6]) / 10 / ref.FT, int(o[7]) / 10 / ref.FT], est=est, old=(int(o[6]) / 10, int(o[7]) / 10)))
    made = json.load(open(S + 'made.json')) if os.path.exists(S + 'made.json') else {}
    ref.fetch(rows, T, made); json.dump(made, open(S + 'made.json', 'w'), sort_keys=True)
    def arctic(r):
        its = [['pgdc_5m' in (made.get(ref.name(ref.under(z, e))) or '') for e in (r['p'], r['q'])] for z in (12, 14)]
        return any(its[0]) and (None not in r['elev'] or all(its[1]))
    from multiprocessing import Pool
    with Pool(2, ref.surveyor, (made, G)) as pool: said = pool.map(ref.ground_of, [(r, T, arctic(r)) for r in rows], chunksize=20)
    ground = {(v[0], v[1]): v[2:] for v in said}; out = collections.Counter(); geoid = ref.load_geoid(G); fails = []
    kept = {ref.key(r) for r in ref.heights(airports, rows, ground, geoid, out)}
    with open(S + 'ground6-out.tsv', 'w') as o:
        for r in rows:
            if ref.key(r) in kept: continue
            c = collections.Counter(); ref.heights(airports, [r], ground, geoid, c); w = [x for x in c if x.startswith('runway: ')][0][8:]
            print(*ref.key(r), w, sep='\t', file=o); fails.append((*ref.key(r), w, r['est']))
    print(len(rows), 'read,', len(kept), 'pass'); print(dict(out))
    for f in fails: print(*f)
    d = sorted(max(abs(r['z'][i] - r['old'][i]) for i in (0, 1)) for r in rows if ref.key(r) in kept)
    print('ends that change height, m: half under %.1f, nine of ten under %.1f, most %.1f' % (d[len(d) // 2], d[int(.9 * len(d))], d[-1]))
    for r in rows:
        if ref.key(r) in kept and max(abs(r['z'][i] - r['old'][i]) for i in (0, 1)) > 8: print('changes most', *ref.key(r), 'stated' if not r['est'] else 'from the ground', 'was', r['old'], 'now', [round(z, 1) for z in r['z']])
