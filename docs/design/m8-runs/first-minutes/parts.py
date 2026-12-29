"""The mean of each part, by stretch: parts.py FILE from to [from to ...] (seconds since the choice)."""
import sys; sys.path.insert(0,'/tmp/claude-0/s/624733534552/scratchpad/hitch')
import read
from collections import defaultdict
P=sys.argv[1]; spans=[tuple(map(float,sys.argv[i:i+2])) for i in range(2,len(sys.argv),2)]
d=[defaultdict(list) for _ in spans]; n=[0]*len(spans); c=[defaultdict(float) for _ in spans]
for ph,t,p,k,note in read.frames(P):
    for i,(a,b) in enumerate(spans):
        if a<=t<b and ph!='before':
            n[i]+=1
            for name,v in p.items(): d[i][name].append(v)
            for name,v in k.items(): c[i][name]+=v
for i,(a,b) in enumerate(spans):
    if not n[i]: continue
    print(f'== {a:g} to {b:g} s: {n[i]} frames;', ' '.join(f'{k} {v/n[i]:.2f}' for k,v in c[i].items()))
    m=lambda x,j: sum(v[j] for v in x)/n[i]
    for name,x in sorted(d[i].items(), key=lambda kv:-m(kv[1],0))[:22]:
        print(f"{name:40} {len(x):6} wall {m(x,0):7.3f} cpu {m(x,1):7.3f} wait {m(x,0)-m(x,1):7.3f} gave {m(x,2):5.2f} worst {max(v[0] for v in x):.1f}")
