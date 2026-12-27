"""Gate A4 as corrected, written before KATL, EHAM, OMDB or VHHH was fetched.

judge3.py <folder> [ICAO...]: reads <folder>/<ICAO>-<x>-<y>.pbf and <folder>/<ICAO>.game (the game's list).
A pair is the two halves of one part of a building: two footprints with the same height and the same base over
one stretch of a shared edge, at least one of them an airport building. It disagrees where the kinds differ or
one is none. An airport building's piece that crosses an edge where the tile across holds other parts over the
same stretch and no other half counts as a pair that disagrees.
"""
import sys,os,glob
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
from collections import Counter
S=sys.argv[1]; AIRPORTS=sys.argv[2:] or ['KATL','EHAM','OMDB','VHHH']
def stretch(r,axis,v):
    o=[a[1-axis]+(v-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]) for a,b in ((r[i-1],r[i]) for i in range(len(r))) if (a[axis]>v)!=(b[axis]>v)]
    return (min(o),max(o)) if o else None
def over(s,t):
    if not s or not t: return False
    o=min(s[1],t[1])-max(s[0],t[0]); return o>0 and o>0.5*min(s[1]-s[0],t[1]-t[0])
P=D=0
for icao in AIRPORTS:
    game={tuple(map(int,l.split()[:5])):l.split()[5] for l in open(f'{S}/{icao}.game')}; B={}; seen=set()
    for p in glob.glob(f'{S}/{icao}-*.pbf'):
        _,x,y=os.path.basename(p)[:-4].split('-'); x,y=int(x),int(y); B[(x,y)]=[]
        for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                key=(x,y,f,round(r[0][0]*4096),round(r[0][1]*4096)); k=game.get(key)
                if k: seen.add(key)
                B[(x,y)].append((r,k,(g.get('render_height'),g.get('render_min_height',0))))
    pairs=0; bad=[]
    for (x,y),v in B.items():
        for dx,dy,ax in ((1,0,0),(0,1,1)):
            w=B.get((x+dx,y+dy))
            if w is None: continue
            mine=[(stretch(r,ax,1.0),k,h) for r,k,h in v]; theirs=[(stretch(r,ax,0.0),k,h) for r,k,h in w]
            for s,k,h in mine:
                for t,m,j in theirs:
                    if (k or m) and h==j and over(s,t):
                        pairs+=1
                        if k!=m: bad.append((x,y,('EW','NS')[ax],k,m,h))
            for one,other in ((mine,theirs),(theirs,mine)):
                for s,k,h in one:
                    o=[(m,j) for t,m,j in other if over(s,t)]
                    if k and o and all(j!=h for _,j in o): pairs+=1; bad.append((x,y,('EW','NS')[ax],k,h,'no other half',o))
    print(icao,'airport buildings',dict(Counter(game.values())),'not matched',len(set(game)-seen),'| A4 pairs',pairs,'disagree',len(bad))
    for b in bad: print('    differs',b)
    P+=pairs; D+=len(bad)
print(f'A4 {D} of {P} = {100*D/max(P,1):.1f}% (limit 5)')
