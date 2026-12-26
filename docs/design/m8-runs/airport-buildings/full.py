# What full tiles hold: an outline of n corners and h courtyards takes n+2h-2 roof triangles and 2n wall ones (n counted over all rings).
import sys,os,glob,math; sys.path.insert(0,S:='/tmp/claude-0/s/087324459038/scratchpad/kbos'); import mvt
A=os.path.dirname(S)+'/all'; CAP=131072
for p in sorted(glob.glob(A+'/????-*-*.pbf')):
    icao,x,y=os.path.basename(p)[:-4].split('-'); lat=math.atan(math.sinh(math.pi*(1-2*(int(y)+.5)/16384))); m=40075016.686*math.cos(lat)/16384
    B=[]
    for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
        if g.get('hide_3d'): continue
        cur=None
        for r in rs:
            a=sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))/2
            if a>0: cur=[len(r),0,a]; B.append(cur)
            elif cur: cur[0]+=len(r); cur[1]+=1; cur[2]+=a
    T=[(3*n+2*h-2,a*m*m) for n,h,a in B]; tot=sum(t for t,_ in T)
    if tot<CAP: continue
    def fill(o):
        used=0; out=[]
        for t,a in o:
            if used+t<=CAP: used+=t
            else: out.append(a)
        return out
    r=[]
    for name,o in (('map order',T),('biggest first',sorted(T,key=lambda v:-v[1]))):
        d=fill(o); r.append(f"{name}: {len(d)} left out, {100*sum(d)/sum(a for _,a in T):.0f}% of the ground built on, biggest {max(d or [0]):.0f} m²")
    print(icao,f'{x}-{y}',len(T),'buildings need',tot,'triangles,','%.2f'%(tot/CAP),'of the cap |',' | '.join(r))
