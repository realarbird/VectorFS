"""Gates A4 and A5 of the second version, written before KSFO, KORD, EDDF or YSSY was fetched.

judge2.py <folder>: reads <folder>/<ICAO>-<x>-<y>.pbf, <folder>/<ICAO>.game (the game's list) and
<folder>/<ICAO>.osm.json (every building with tags and a center, from an Overpass server).
A4 is judge.py's: two footprints over one stretch of a shared edge, one of them an airport building; it
disagrees where the kinds differ or one is none.
A5: an airport building is known where the center of an OSM building with a telling tag lies in its piece.
Right wins where both do. It's wrong where only a wrong one does. The limit is wrong / known.
"""
import sys,os,glob,json,math
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
from collections import Counter
S=sys.argv[1]; AIRPORTS=sys.argv[2:] or ['KSFO','KORD','EDDF','YSSY']
RIGHT={'hangar','terminal','transportation','industrial','warehouse','cargo','service','airport','aviation','manufacture','air_cargo','jet_bridge'}
WRONG={'hotel','office','parking','garage','garages','carport','residential','apartments','house','detached','terrace','dormitory','retail','supermarket','shop','mall','school','kindergarten','university','college','church','mosque','temple','chapel','hospital','train_station','stadium','sports_hall','sports_centre','barn','farm','greenhouse','fire_station','police','government','public','civic'}
AMENITY={'parking','school','place_of_worship','hospital','fire_station','police','university','college'}
def verdict(t):
    b=t.get('building','')
    if t.get('aeroway') in('terminal','hangar') or b in RIGHT: return 'right'
    if b in WRONG or t.get('amenity') in AMENITY or t.get('tourism') in('hotel','museum') or t.get('railway')=='station' or 'office' in t: return 'wrong'
def inside(p,r):
    c=False
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[1]>p[1])!=(b[1]>p[1]) and p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]: c=not c
    return c
def stretch(r,axis,v):
    o=[a[1-axis]+(v-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]) for a,b in ((r[i-1],r[i]) for i in range(len(r))) if (a[axis]>v)!=(b[axis]>v)]
    return (min(o),max(o)) if o else None
def world(lat,lon):
    return (lon+180)/360*16384,(1-math.asinh(math.tan(math.radians(lat)))/math.pi)/2*16384
P=D=K=X=0
for icao in AIRPORTS:
    game={tuple(map(int,l.split()[:5])):l.split()[5] for l in open(f'{S}/{icao}.game')}
    osm=[(world(*[(e.get('center') or e)[k] for k in('lat','lon')]),verdict(e['tags']),e['tags']) for e in json.load(open(f'{S}/{icao}.osm.json'))['elements'] if e.get('tags')]
    osm=[o for o in osm if o[1]]; B={}; known={}; seen=set()
    for p in glob.glob(f'{S}/{icao}-*.pbf'):
        _,x,y=os.path.basename(p)[:-4].split('-'); x,y=int(x),int(y); B[(x,y)]=[]
        for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                key=(x,y,f,round(r[0][0]*4096),round(r[0][1]*4096)); k=game.get(key); B[(x,y)].append((r,k))
                if k:
                    seen.add(key); hits=[(v,t) for (a,b),v,t in osm if 0<=a-x<1 and 0<=b-y<1 and inside((a-x,b-y),r)]
                    if hits: known[key]=(k,'right' if any(v=='right' for v,_ in hits) else 'wrong',hits)
    pairs=0; bad=[]
    for (x,y),v in B.items():
        for dx,dy,ax in ((1,0,0),(0,1,1)):
            for r,k in v:
                s=stretch(r,ax,1.0)
                for q,m in B.get((x+dx,y+dy),[]) if s else []:
                    t=stretch(q,ax,0.0)
                    if not t or not(k or m): continue
                    o=min(s[1],t[1])-max(s[0],t[0])
                    if o>0 and o>0.5*min(s[1]-s[0],t[1]-t[0]):
                        pairs+=1
                        if k!=m: bad.append((x,y,('EW','NS')[ax],k,m,round(o*4096)))
    wrong=[v for v in known.values() if v[1]=='wrong']
    print(icao,'airport buildings',dict(Counter(game.values())),'not matched',len(set(game)-seen),'| A4 pairs',pairs,'disagree',len(bad),'| A5 known',len(known),'wrong',len(wrong))
    for b in bad: print('    differs',b)
    for k,_,h in wrong: print('    wrong',k,[{a:b for a,b in t.items() if a in('building','amenity','tourism','office','railway')} for _,t in h])
    P+=pairs; D+=len(bad); K+=len(known); X+=len(wrong)
print(f'A4 {D} of {P} = {100*D/max(P,1):.1f}% (limit 5)   A5 {X} of {K} = {100*X/max(K,1):.1f}% (limit 10)')
