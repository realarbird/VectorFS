#!/usr/bin/env python3
"""Reads weather reports group by group, written apart from the Rust (docs/design/m8-weather-reports.md).

  reports.py raw METARS.csv.gz      the reports of NOAA's cache file, one a line
  reports.py pick METARS.csv.gz...  the fixture: real reports, each with what its fields should be
  reports.py compare READ.tsv       the Rust's reading of every report beside this one
  reports.py changes OLD.tsv NEW.tsv   what changed between two of the Rust's readings, by field

READ.tsv is what `every_report_of_an_hour_is_written_out` in crates/vfs-world/tests/weather_reports.rs writes.
"""
import collections, csv, gzip, re, sys

FIELDS = ['direction', 'speed', 'gust', 'turbulence', 'qnh', 'temperature', 'visibility', 'cover', 'base', 'layers']
# The weather before the report, which a field the report leaves out keeps.
BEFORE = dict(direction=7., speed=3.25, gust=4.5, turbulence=.125, qnh=1000.5, temperature=-55., visibility=12345.)
COVER = {'FEW': .2, 'SCT': .45, 'BKN': .75, 'OVC': 1., 'VV': 1.}
AFTER = {'TEMPO', 'BECMG', 'NOSIG', 'RMK'}

def reports(path):
    lines = gzip.open(path, 'rt', encoding='utf-8', errors='replace').read().split('\n')
    head = next(n for n, line in enumerate(lines) if line.startswith('raw_text'))
    return [row[0].strip().upper() for row in list(csv.reader(lines[head:]))[1:] if row and row[0].strip()]

def degrees(text): return -float(text[1:]) if text[0] == 'M' else float(text)

def read(raw):
    """Each field, and which of the ways the Rust is known to misread a report this one has."""
    got, odd, layers, said = dict(BEFORE), set(), [], set()
    words = raw.split()
    end = next((n for n, w in enumerate(words) if w in AFTER), len(words))
    words = words[:end]
    for n, w in enumerate(words):
        def first(field):
            fresh = field not in said; said.add(field); return fresh
        if (m := re.fullmatch(r'(\d{3}|VRB)(\d{2,3})(?:G(\d{2,3}))?(KT|MPS)', w)) and first('wind'):
            unit = .514444 if m[4] == 'KT' else 1.
            if m[1] != 'VRB': got['direction'] = float(m[1])
            got['speed'] = float(m[2])*unit; got['gust'] = float(m[3] or m[2])*unit
            got['turbulence'] = min(1., max(0., got['gust']-got['speed'])/12)
        elif m := re.fullmatch(r'([PM]?)(\d+)(?:/(\d+))?SM', w):
            if not first('visibility'): continue
            miles = int(m[2])/int(m[3] or 1)
            if m[3] and n and re.fullmatch(r'\d+', words[n-1]): miles += int(words[n-1])
            got['visibility'] = miles*1609.344
        elif (m := re.fullmatch(r'(\d{4})(NDV)?', w)) and first('visibility'):
            got['visibility'] = 50000. if m[1] == '9999' else float(m[1])
        elif m := re.fullmatch(r'(M?\d\d)/(M?\d\d|//)?', w):
            if not first('temperature'): continue
            got['temperature'] = degrees(m[1])
            if m[2] in (None, '//'): odd.add('no dew point')
        elif (m := re.fullmatch(r'Q(\d{4})=?', w)) and 'Q' not in said:
            said.add('Q'); got['qnh'] = float(m[1])
        elif (m := re.fullmatch(r'A(\d{4})=?', w)) and not said & {'A', 'Q'}:
            said.add('A'); got['qnh'] = float(m[1])/100*33.8638867
        elif m := re.fullmatch(r'(FEW|SCT|BKN|OVC|VV)(\d{3})(CB|TCU|/+)?', w):
            layers.append((m[1], float(m[2])*30.48))
    got['cover'] = max([COVER[a] for a, _ in layers], default=0.)
    got['base'] = min([3000.]+[b for _, b in layers])
    if 'CAVOK' in words: got['visibility'], got['cover'] = 50000., 0.
    got['layers'] = ' '.join(f'{a}{round(b/30.48):03}' for a, b in layers)
    return got, odd

def show(got): return [got[f] if f == 'layers' else f'{got[f]:.6f}' for f in FIELDS]

def written(path):
    rows = {}
    for line in open(path, encoding='utf-8'):
        raw, *values = line.rstrip('\n').split('\t')
        rows[raw] = values
    return rows

def same(a, b): return a == b or (a and b and not re.search(r'[A-Z]', a+b) and abs(float(a)-float(b)) < 1e-5)
def differ(a, b): return [f for f, x, y in zip(FIELDS, a, b) if not same(x, y)]

def compare(path):
    rows, kinds, rest = written(path), collections.Counter(), []
    for raw, values in rows.items():
        if values == ['refused']: kinds['refused'] += 1; print('refused:', raw[:120]); continue
        got, odd = read(raw)
        if fields := differ(values, show(got)):
            if odd: kinds[' and '.join(sorted(odd))] += 1
            else: rest.append((raw, fields, values, show(got)))
    print(len(rows), 'reports; read otherwise, of the kinds known:', dict(kinds), '; others:', len(rest))
    for raw, fields, a, b in rest:
        print('  ', raw[:120], '|', [(f, a[FIELDS.index(f)], b[FIELDS.index(f)]) for f in fields])

def changes(old, new):
    old, new = written(old), written(new); assert old.keys() == new.keys()
    count, examples, unmarked, total = collections.Counter(), collections.defaultdict(list), 0, 0
    for raw, a in old.items():
        if not (fields := differ(a, new[raw]) if len(a) == len(new[raw]) else ['refused']): continue
        total += 1
        unmarked += not (AFTER & set(raw.split()) or re.search(r'\d(CB|TCU)\b', raw))
        for f in fields:
            count[f] += 1
            examples[f].append((raw, '' if f == 'refused' else f'{a[FIELDS.index(f)]} -> {new[raw][FIELDS.index(f)]}'))
    print(total, 'of', len(old), 'change:', dict(count), '; with neither a marker nor CB or TCU:', unmarked)
    for f, all_ in examples.items():
        for raw, how in all_[::max(1, len(all_)//4)][:4]: print(f'  {f}: {how} | {raw[:150]}')

def pick(paths):
    """Real reports for each case, the first of each in the files' order."""
    found, all_ = [], [r for p in paths for r in reports(p)]
    def take(n, test):
        some = [r for r in all_ if r not in found and len(r) < 170 and not read(r)[1] and test(r)][:n]
        assert len(some) == n, (test.__code__.co_firstlineno, len(some)); found.extend(some)
    def after(raw, marker):
        words = raw.split(); at = next((w for w in words if w in AFTER), None)
        return raw[raw.index(at):] if at == marker else ''
    def body(raw): return re.split(r'\b(?:TEMPO|BECMG|NOSIG|RMK)\b', raw)[0]
    cloud = r'\b(FEW|SCT|BKN|OVC|VV)\d{3}\b'
    take(2, lambda r: re.search(cloud, after(r, 'TEMPO')))
    take(2, lambda r: re.search(cloud, after(r, 'BECMG')))
    take(1, lambda r: re.search(r'\s[0-8]\d{3}\s', after(r, 'TEMPO')) and 'CAVOK' in body(r))
    take(1, lambda r: re.search(r'\sCAVOK', after(r, 'BECMG')))
    take(2, lambda r: after(r, 'NOSIG') and re.search(r'RMK', r))
    take(3, lambda r: re.search(r'\s[0-4]\d{3}\s', after(r, 'RMK')) and not re.search(r'SM|\s\d{4}\s|CAVOK', body(r)))
    take(1, lambda r: re.search(r'\bQ\d{4}\b', after(r, 'RMK')) and re.search(r'\bA\d{4}\b', body(r)))
    take(2, lambda r: re.search(cloud, after(r, 'RMK')))
    take(3, lambda r: re.search(r'\d{3}CB\b', body(r)) and not re.search(cloud, body(r)))
    take(2, lambda r: re.search(r'\d{3}TCU\b', body(r)) and not re.search(cloud, body(r)))
    take(1, lambda r: re.search(r'\d{3}CB\b', body(r)) and re.search(r'\d{3}TCU\b', body(r)))
    take(2, lambda r: re.search(r'\d{3}(CB|TCU)\b', after(r, 'TEMPO')) and not re.search(r'\d(CB|TCU)', body(r)))
    take(1, lambda r: re.search(r'G\d\dKT', body(r)) and re.search(r'\d \d/\dSM', body(r)))
    take(1, lambda r: 'VRB' in body(r) and 'MPS' in body(r))
    take(1, lambda r: re.search(r'\sM\d/\dSM\s', body(r)))
    take(1, lambda r: re.search(r'\s9999NDV\s', body(r)))
    take(2, lambda r: re.search(r'\s0\d{3}NDV\s', body(r)))
    shortest = min((r for r in all_ if 'RMK' in r.split() and not read(r)[1] and r not in found), key=lambda r: len(body(r)))
    found.append(shortest)
    for raw in found: print('\t'.join([raw]+show(read(raw)[0])))

if __name__ == '__main__':
    what, *rest = sys.argv[1:]
    if what == 'raw': print('\n'.join(reports(rest[0])))
    else: {'pick': lambda: pick(rest), 'compare': lambda: compare(rest[0]), 'changes': lambda: changes(*rest)}[what]()
