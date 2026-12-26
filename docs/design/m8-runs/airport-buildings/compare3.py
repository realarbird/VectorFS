# compare3.py <folder> <scripts> NAME: A2, A3 and A7's bytes of the third version at one airport, mesh-old-NAME.txt against
# mesh-new-NAME.txt, and the pieces whole3.py found (NAME.script). compare2.py with the names as an argument.
import sys,os,glob,math
S=sys.argv[1]; R=sys.argv[2]; N=sys.argv[3]; sys.path.insert(0,R); import mvt
from collections import Counter
def seg(p,a,b):
    dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy
    t=0 if L==0 else max(0,min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L)); return math.hypot(p[0]-a[0]-t*dx,p[1]-a[1]-t*dy)
def inside(p,r):
    c=False
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[1]>p[1])!=(b[1]>p[1]) and p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]: c=not c
    return c
mine={tuple(map(int,l.split()[:5])) for l in open(f'{S}/{N}.script')}; shapes={}
for p in glob.glob(f'{S}/{N}-*.pbf'):
    _,x,y=os.path.basename(p)[:-4].split('-'); x,y=int(x),int(y)
    for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
        for r in rs:
            if (x,y,f,round(r[0][0]*4096),round(r[0][1]*4096)) in mine: shapes.setdefault(f'{x}-{y}',[]).append([(a*4096,b*4096) for a,b in r])
def read(p):
    tiles={}; tri={}
    for l in open(p):
        w=l.split()
        if w[0]=='tile': tiles[(w[1],w[2])]=(int(w[4]),w[5:])
        else: tri.setdefault(w[1],Counter())[(w[2],float(w[3]),float(w[4]))]+=1
    return tiles,tri
(o,ot),(n,nt)=read(f'{S}/mesh-old-{N}.txt'),read(f'{S}/mesh-new-{N}.txt'); assert o.keys()==n.keys()
bare=[k for k in o if o[k][0]==0]; print(N,'A2: no apron in or around:',len(bare),'meshes, differing',sum(o[k]!=n[k] for k in bare))
rest=[k for k in o if o[k][0]]; print('    with one:',len(rest),'meshes, differing',[k for k in rest if o[k]!=n[k]])
other=[(k,[a[i-1] for i in range(1,len(a)) if a[i]!=b[i] and a[i-1] not in('vertices','indices')]) for k in rest for a,b in [(o[k][1],n[k][1])]]
print('    differing in more than the buildings:',[v for v in other if v[1]])
ch=bad=0
for t in ot:
    d=(ot[t]-nt[t])+(nt[t]-ot[t])
    for (h,a,b),c in d.items():
        ch+=c; bad+=0 if any(inside((a,b),s) or min(seg((a,b),s[i-1],s[i]) for i in range(len(s)))<1.5 for s in shapes.get(t,[])) else c
print('A3: triangles that differ',ch,'off every airport building',bad)
for det in ('Near','Far'):
    f=lambda d,w:sum(int(v[1][v[1].index(w)+1]) for k,v in d.items() if k[1]==det); print('A7:',det,'bytes',f(o,'bytes'),f(n,'bytes'),'triangles',f(o,'triangles'),f(n,'triangles'))
