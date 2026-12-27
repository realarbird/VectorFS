"""Pairs the halves of a building over a tile's edge by the outline both tiles hold in the strip round the edge."""
import sys,collections
S='/tmp/claude-0/s/624733534552/scratchpad/'
B=collections.defaultdict(dict)
for l in open(S+'run/halves.txt'):
    n,x,y,d,i,p,e,h,mh,hide,found,look,rings=l.rstrip('\n').split('\t')
    if hide=='true': continue
    e=int(e); R=[[tuple(int(v)/e*4096 for v in q.split(',')) for q in r.split(';')] for r in rings.split('|')]
    B[(n,int(x),int(y),d)][(int(i),int(p))]=dict(h=h,mh=mh,found=found,look=look,R=R)
def spans(R,y):
    xs=sorted(a[0]+(y-a[1])*(b[0]-a[0])/(b[1]-a[1]) for r in R for a,b in zip(r,r[1:]+r[:1]) if (a[1]>y)!=(b[1]>y))
    return list(zip(xs[::2],xs[1::2]))
def clip(s,lo,hi): return [(max(a,lo),min(b,hi)) for a,b in s if min(b,hi)>max(a,lo)]
L=lambda s:sum(b-a for a,b in s)
def inter(s,t): return sum(max(0,min(a[1],b[1])-max(a[0],b[0])) for a in s for b in t)
sw=lambda R:[[(q[1],q[0]) for q in r] for r in R]
W=60.0
def strip(R,at):  # R with x across the edge: spans inside at-W..at+W by rows 1 unit apart
    ys=[q[1] for r in R for q in r]; o={}
    for y in range(int(min(ys)),int(max(ys))+1):
        c=clip(spans(R,y+.37),at-W,at+W)
        if c: o[y]=c
    return o
def own(R):
    ys=[q[1] for r in R for q in r]
    return sum(L(clip(spans(R,y+.37),0,4096)) for y in range(max(0,int(min(ys))),min(4095,int(max(ys)))+1))
T=collections.Counter(); show=collections.defaultdict(list); third=0
for d in ('Near','Far'):
    for (n,x,y,dd),here in sorted(B.items()):
        if dd!=d: continue
        for dx,dy in ((1,0),(0,1)):
            there=B.get((n,x+dx,y+dy,d))
            if not there: continue
            f=(lambda R:R) if dx else sw
            C=[]
            for k,b in there.items():
                R=[[(q[0]+4096,q[1]) for q in r] for r in f(b['R'])]
                if min(q[0] for r in R for q in r)<=4096+W: 
                    s=strip(R,4096)
                    if s: C.append((k,b,s,min(s),max(s)))
            for k,a in here.items():
                R=f(a['R'])
                if max(q[0] for r in R for q in r)<4096-W: continue
                s=strip(R,4096)
                if not s: continue
                lo,hi=min(s),max(s); sa=sum(map(L,s.values()))
                for k2,b,t,lo2,hi2 in C:
                    if hi2<lo or lo2>hi or (a['found']=='-' and b['found']=='-'): continue
                    i=sum(inter(s[r],t[r]) for r in s if r in t); u=sa+sum(map(L,t.values()))-i
                    sb=sum(map(L,t.values()))
                    if min(sa,sb)<=0 or i/min(sa,sb)<0.9: continue
                    # straddles: ground on both sides of the edge
                    left=sum(L(clip(v,4096-W,4096)) for v in s.values()); right=sum(L(clip(v,4096,4096+W)) for v in s.values())
                    oa,ob=own(a['R']),own(b['R'])
                    if oa<=1 or ob<=1: T[d,'a half with no ground of its own']+=1; 
                    else:
                        T[d,'pairs']+=1
                        la,lb=a['look'],b['look']; pa,pb=la.rsplit('/plant',1)[0],lb.rsplit('/plant',1)[0]
                        hs='same mapped height' if (a['h'],a['mh'])==(b['h'],b['mh']) else 'mapped heights differ'
                        if 'undrawn' in (la,lb): r='both undrawn' if la==lb else 'one undrawn'
                        elif pa!=pb: r='look differs'
                        elif la!=lb: r='one dressed, one not' if la.split('/dressed')[1]!=lb.split('/dressed')[1] else 'only the count of plant differs'
                        else: r='same'
                        T[d,hs,r]+=1
                        if r not in('same','only the count of plant differs') and not (r=='look differs' and hs!='same mapped height'): show[d,r].append((n,x,y,'E' if dx else 'S',k,k2,round(i/u,2),hs,a['found'],b['found'],la,lb))
for k in sorted(T): print(*k,T[k],sep=' | ')
for k,v in show.items():
    print('==',*k,len(v))
    for r in v[:14]: print('  ',*r)
