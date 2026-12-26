"""Claude2 review of 6c23c8e1: what full tiles leave out by ground alone, and by ground x height.

by_height.py <folder with mvt.py> <folder of x-y.pbf>: z14 OpenFreeMap tiles of planet 20261220_080001_pt. Counts 3n+2h-2
triangles a part against 122,880, near tiles only, so it is close to the build and not the same."""
import sys,math
sys.path.insert(0,sys.argv[1]); import mvt
T=['6069-9298','6069-9297','6068-9298','6070-9297','6068-9297','14551-6458','14551-6457','14355-6499','14356-6499','2805-6547','4832-6162']
CAP=131072-8192
for t in T:
    x,y=map(int,t.split('-')); lat=math.atan(math.sinh(math.pi*(1-2*(y+.5)/16384))); m=40075016.686*math.cos(lat)/16384
    P=[]
    for f,ty,g,rs in dict(mvt.layers(mvt.load(f'{sys.argv[2]}/{t}.pbf'))).get('building',[]):
        if g.get('hide_3d'): continue
        cur=None
        for r in rs:
            a=sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))/2*m*m
            if a>0:
                h=g.get('render_height') or 0; h=h if h>0 else min(24,max(4,3+.18*a**.5))
                xs=[p[0]*m for p in r]; ys=[p[1]*m for p in r]
                cur=dict(a=a,h=h,lo=g.get('render_min_height') or 0,n=len(r),c=0,b=(min(xs),min(ys),max(xs),max(ys))); P.append(cur)
            elif cur: cur['a']+=a; cur['n']+=len(r); cur['c']+=1
    for p in P: p['t']=3*p['n']+2*p['c']-2
    def cut(key):
        over=sum(p['t'] for p in P)-CAP; gone=[]
        for p in sorted(P,key=key):
            if over<=0: break
            gone.append(p); over-=p['t']
        return gone
    tot=sum(p['a'] for p in P)
    print(t)
    for name,key in (('ground',lambda p:p['a']),('ground x height',lambda p:p['a']*p['h'])):
        g=cut(key); ids=set(map(id,g)); kept=[p for p in P if id(p) not in ids]
        big=[p for p in kept if p['h']>=20]
        near=lambda p:any(q['b'][0]-3<=p['b'][2] and q['b'][2]+3>=p['b'][0] and q['b'][1]-3<=p['b'][3] and q['b'][3]+3>=p['b'][1] for q in big)
        tall=[p for p in g if p['h']>=20]; alone=[p for p in tall if not near(p)]
        # walls a pilot sees: perimeter-ish times height
        print('  by %-16s left out %5d, %4.1f%% of the ground, %4.1f%% of the volume, biggest %5.0f m2 | 20 m+ %3d, not within 3 m of a drawn one that tall %3d, of them 50 m+ %3d'%(name,len(g),100*sum(p['a'] for p in g)/tot,100*sum(p['a']*p['h'] for p in g)/sum(p['a']*p['h'] for p in P),max([p['a'] for p in g] or [0]),len(tall),len(alone),sum(p['h']>=50 for p in alone)), sorted([(round(p['h']),round(p['a'])) for p in alone],reverse=True)[:4])
