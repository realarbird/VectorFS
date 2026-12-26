# Gates A4 and A5, defined before any result was seen.
# A5: an airport building is outside where its footprint's centroid, in its tile, lies in no 'aerodrome' polygon there.
# A4: a pair is two building footprints in tiles side by side that cross their shared edge over the same stretch
#     (overlapping by over half the shorter), at least one of them an airport building. It disagrees where the
#     kinds differ, or one is none. A part too small to count, because the edge cut it, disagrees too.
import sys,os,glob,math
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
from collections import Counter
S=sys.argv[1]  # holds dl-four/<ICAO>-<x>-<y>.pbf and kbos/air-<ICAO>.txt
def inside(p,r):
    c=False
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[1]>p[1])!=(b[1]>p[1]) and p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]: c=not c
    return c
def centroid(r):
    A=X=Y=0
    for i in range(len(r)):
        (a,b),(c,d)=r[i-1],r[i]; k=a*d-c*b; A+=k; X+=(a+c)*k; Y+=(b+d)*k
    return (X/(3*A),Y/(3*A)) if A else r[0]
def stretch(r,axis,v):
    o=[]
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[axis]>v)!=(b[axis]>v): o.append(a[1-axis]+(v-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]))
    return (min(o),max(o)) if o else None
allp=alld=alln=allo=0
for icao in ('KJFK','KLAX','EGLL','RJTT'):
    game={}
    for l in open(f'{S}/kbos/air-{icao}.txt'):
        x,y,f,a,b,k=l.split(); game[(int(x),int(y),int(f),int(a),int(b))]=k
    B={}; out=[]; seen=set()
    for p in glob.glob(f'{S}/dl-four/{icao}-*.pbf'):
        _,x,y=os.path.basename(p)[:-4].split('-'); x,y=int(x),int(y); L=dict(mvt.layers(mvt.load(p)))
        ad=[r for f,t,g,rs in L.get('aeroway',[]) if t==3 and g.get('class')=='aerodrome' for r in rs]
        B[(x,y)]=[]
        for f,t,g,rs in L.get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                key=(x,y,f,round(r[0][0]*4096),round(r[0][1]*4096)); k=game.get(key); B[(x,y)].append((r,k,g.get('render_height')))
                if k:
                    seen.add(key)
                    if not any(inside(centroid(r),q) for q in ad): out.append(key+(k,))
    missing=set(game)-seen
    pairs=dis=0; bad=[]
    for (x,y),v in B.items():
        for (dx,dy,axis) in ((1,0,0),(0,1,1)):
            w=B.get((x+dx,y+dy))
            if w is None: continue
            mine=[(stretch(r,axis,1.0),k) for r,k,h in v]; theirs=[(stretch(r,axis,0.0),k) for r,k,h in w]
            for s,k in mine:
                if not s: continue
                for t,m in theirs:
                    if not t or not(k or m): continue
                    o=min(s[1],t[1])-max(s[0],t[0])
                    if o>0.5*min(s[1]-s[0],t[1]-t[0]) and o>0:
                        pairs+=1
                        if k!=m: dis+=1; bad.append((x,y,'EW' if axis==0 else 'NS',k,m,round(o*4096)))
    print(icao,'airport buildings',dict(Counter(game.values())),'not matched',len(missing),'| A5 outside',len(out),'| A4 pairs',pairs,'disagree',dis)
    for o in out: print('    outside',o)
    for b in bad: print('    differs',b)
    allp+=pairs; alld+=dis; alln+=len(game); allo+=len(out)
print(f'A4 {alld} of {allp} = {100*alld/max(allp,1):.1f}% (limit 5)   A5 {allo} of {alln} = {100*allo/max(alln,1):.1f}% (limit 5)')
