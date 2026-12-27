import sys,glob,os,math
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
from collections import defaultdict,Counter
LAT=float(sys.argv[2]); M=40075016.686*math.cos(math.radians(LAT))/16384
def area(r): return sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))/2
def seg(p,a,b):
    dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy
    t=0 if L==0 else max(0,min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L))
    return math.hypot(p[0]-a[0]-t*dx,p[1]-a[1]-t*dy)
def inside(p,r):
    c=False
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[1]>p[1])!=(b[1]>p[1]) and p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]: c=not c
    return c
def dist(P,R):
    if any(inside(p,R) for p in P) or any(inside(q,P) for q in R): return 0
    return min([seg(p,R[i-1],R[i]) for p in P for i in range(len(R))]+[seg(q,P[i-1],P[i]) for q in R for i in range(len(P))])
kinds=Counter(); halves=defaultdict(list); fid=Counter(); n=0; geoms=Counter()
for p in sorted(glob.glob(sys.argv[1]+'/*.pbf')):
    x,y=map(int,os.path.basename(p)[:-4].split('-')); L=dict(mvt.layers(mvt.load(p)))
    S=lambda r:[(a*M,b*M) for a,b in r]
    ap=[S(r) for f,t,g,rs in L.get('aeroway',[]) if t==3 and g.get('class')=='apron' for r in rs]
    ga=[S(rs[0])[0] for f,t,g,rs in L.get('aeroway',[]) if g.get('class')=='gate']
    ad=[S(r) for f,t,g,rs in L.get('aeroway',[]) if t==3 and g.get('class')=='aerodrome' for r in rs]
    for f,t,g,rs in L.get('aeroway',[]): geoms[(g.get('class'),t)]+=1
    for f,t,g,rs in L.get('building',[]):
        if g.get('hide_3d'): continue
        for r in rs:
            P=S(r); A=area(P)
            if A<800: continue   # outer rings are positive in tile space
            n+=1; h=g.get('render_height',0)
            d=min([dist(P,R) for R in ap],default=9e9); dg=min([min(seg(q,P[i-1],P[i]) for i in range(len(P))) for q in ga],default=9e9)
            in_ad=any(inside(P[0],R) for R in ad)
            cut=[e for e,i,v in(('W',0,0),('E',0,M),('N',1,0),('S',1,M)) if (min(q[i] for q in P)<=v if v==0 else max(q[i] for q in P)>=v)]
            k=('term' if dg<=40 else 'hangar') if d<=20 and h<=30 else ('aerodrome only' if in_ad else 'no')
            kinds[k]+=1
            if cut or k!='no': halves[f].append((x,y,k,round(A),h,round(min(d,9999)),round(min(dg,9999)),''.join(cut),in_ad))
print(n,'buildings of 800 m2 or more;',dict(kinds)); print(dict(geoms))
print('cut at an edge, with the verdict of each part:')
for f,v in halves.items():
    if len(v)>1 or any(a[7] for a in v):
        if any(a[2]!='no' for a in v): print(f,v)
print('all airside, uncut:')
for f,v in halves.items():
    for a in v:
        if a[2] in('term','hangar') and not a[7]: print('  ',f,a[2:9])
