import sys,os,glob; sys.path.insert(0,sys.argv[1]); import mvt
from collections import Counter
def stretch(r,axis,v):
    o=[a[1-axis]+(v-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]) for a,b in ((r[i-1],r[i]) for i in range(len(r))) if (a[axis]>v)!=(b[axis]>v)]
    return (min(o),max(o)) if o else None
for d,icao in [(sys.argv[2]+'/run2',a) for a in('KSFO','KORD','EDDF','YSSY')]+[(sys.argv[2]+'/spent',a) for a in('KJFK','KLAX','EGLL','RJTT')]:
    game={tuple(map(int,l.split()[:5])):l.split()[5] for l in open(f'{d}/{icao}.game')}; B={}
    for p in glob.glob(f'{d}/{icao}-*.pbf'):
        _,x,y=os.path.basename(p)[:-4].split('-'); x,y=int(x),int(y); B[(x,y)]=[]
        for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                B[(x,y)].append((r,game.get((x,y,f,round(r[0][0]*4096),round(r[0][1]*4096))),(g.get('render_height'),g.get('render_min_height',0))))
    same=Counter(); diff=Counter(); lone=[]
    for (x,y),v in B.items():
        for dx,dy,ax in ((1,0,0),(0,1,1)):
            for A,C,sa,sc in ((v,B.get((x+dx,y+dy)),1.0,0.0),(B.get((x+dx,y+dy)),v,0.0,1.0)):
                if A is None or C is None: continue
                for r,k,h in A:
                    s=stretch(r,ax,sa)
                    if not s: continue
                    hit=[]; oth=[]
                    for q,m,j in C:
                        t=stretch(q,ax,sc)
                        if not t: continue
                        o=min(s[1],t[1])-max(s[0],t[0])
                        if o>0 and o>0.5*min(s[1]-s[0],t[1]-t[0]): (hit if j==h else oth).append((m,j))
                    for m,j in hit:
                        if k or m: same[k==m]+=1
                    for m,j in oth:
                        if (k or m) and k!=m: diff[(h,j)]+=1
                    if k and not hit and oth: lone.append((x,y,k,h,oth,round((s[1]-s[0])*4096)))
    print(icao,'same part: agree',same[True],'disagree',same[False],'| other parts over it, kinds differ',sum(diff.values()),dict(list(diff.items())[:6]),'| an airport piece with only another part across:',lone[:6])
