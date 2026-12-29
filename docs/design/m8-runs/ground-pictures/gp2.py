"""GP2: what comes and what is built from 50 s after the start until the view changes to the seat (95 s), standing. And GP1: the whole flight. usage: gp2.py NAME..."""
import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
from collections import Counter
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"
for n in sys.argv[1:]:
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); seat=next((f[1]-rel for f in r.all if "view: seat" in f[5]),95)
    w=[f for f in r.all if f[0]=="standing" and 50<=f[1]-rel<seat-1]; s=w[-1][1]-w[0][1]; a=lambda k: sum(f[4].get(k,0) for f in w)
    K=[l.split()[1] for l in open(F+"requests/"+n+".txt")]; c=Counter(K)
    print(f"{n}: standing {s:.0f} s: {a('pictures'):.0f} pictures came ({a('pictures')/s:.1f} a second), {a('pictures first asked for'):.0f} for the first time; {a('nodes'):.0f} pieces built ({a('nodes')/s:.1f} a second). Whole flight: {len(K)} asked, {len(c)} different, {100*(len(K)/len(c)-1):.1f}% over")
