import sys,os; sys.path.insert(0,'/tmp/claude-0/s/624733534552/scratchpad/py'); import mvt
exec(open('/tmp/claude-0/s/624733534552/scratchpad/py/parts.py').read().split("for grp in")[0])
S0='/tmp/claude-0/s/624733534552/scratchpad/'
import collections; C=collections.Counter()
for k,v in sorted(Pa.items()):
    if v[2]>=0 or v[0] or not Ta[k[:2]]['invalid'] or Ta[k[:2]]['limited']: continue
    w,n=want(v[3],v[1])
    if w<=1: continue
    x,y=k[1].split('-'); p=next(q for q in (f'{S0}{d}/{k[0]}/{x}/{y}.vft' for d in ('ab','ab5')) if os.path.exists(q))
    open(S0+'one.pbf','wb').write(open(p,'rb').read()[4:]); f=dict(mvt.layers(mvt.load(S0+'one.pbf')))['building'][k[2]]
    g=f[2]; h,m=g.get('render_height'),g.get('render_min_height',0)
    why='base at or over its roof' if h is not None and m>=h else 'other'; C[why]+=1
    print(*k,'courtyards',n,'map',round(w),'height',h,'base',m,why,'points',v[3].count(';')+1+n)
print(C)
