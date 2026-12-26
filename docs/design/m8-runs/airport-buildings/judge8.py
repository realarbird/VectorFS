"""Gate C5 of m8-full-tiles.md: judge8.py <run-7-timing.txt>. The least round of each side, all turns together."""
import sys,re
t={}
for l in open(sys.argv[1]):
    w=l.split()
    if l.startswith('#') or 'rounds' not in l: continue
    r=[float(a)*(1e-3 if u=='ms' else 1) for a,u in re.findall(r'([\d.]+)(ms|s)\b',l.split('rounds')[1].split(']')[0])]
    t.setdefault(w[0],{}).setdefault(w[1],[]).append(min(r))
worst=0
for k,v in t.items():
    o,n=min(v['old']),min(v['new']); r=n/o
    if k=='KBOS': print(f'KBOS: {o:.4f} s then {n:.4f}, {100*(r-1):+.2f}% (limit 1%), turn by turn',['%+.1f'%(100*(b/a-1)) for a,b in zip(v['old'],v['new'])])
    else: worst=max(worst,r); print(f'{k}: {1000*o:.0f} ms then {1000*n:.0f}, {r:.2f} times')
print(f'full tiles: {len(t)-1}, the worst {worst:.2f} times (limit 2.5)')
