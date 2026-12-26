"""The third version's rule done again, sharing no code with airside.rs: every airport building of a set of tiles.

whole3.py <folder> <prefix> <latitude>: reads <folder>/<prefix><x>-<y>.pbf, prints lines as the game's list does.
Pieces are joined by union-find over all the tiles at once, where the game joins them tile by tile.
"""
import sys,os,glob,math
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
folder,prefix,lat=sys.argv[1],sys.argv[2],float(sys.argv[3])
M=40075016.686*math.cos(math.radians(lat))/16384
def area(r): return sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))/2
def seg(p,a,b):
    dx,dy=b[0]-a[0],b[1]-a[1]; L=dx*dx+dy*dy
    t=0 if L==0 else max(0,min(1,((p[0]-a[0])*dx+(p[1]-a[1])*dy)/L))
    return math.hypot(p[0]-a[0]-t*dx,p[1]-a[1]-t*dy)
def inside(p,rs):
    c=False
    for r in rs:
        for i in range(len(r)):
            a,b=r[i-1],r[i]
            if (a[1]>p[1])!=(b[1]>p[1]) and p[0]<(b[0]-a[0])*(p[1]-a[1])/(b[1]-a[1])+a[0]: c=not c
    return c
def cross(a,b,c,d):
    s=lambda p,q,r:(q[0]-p[0])*(r[1]-p[1])-(q[1]-p[1])*(r[0]-p[0])
    return s(a,b,c)*s(a,b,d)<0 and s(c,d,a)*s(c,d,b)<0
def box(rs): return min(p[0] for p in rs[0]),min(p[1] for p in rs[0]),max(p[0] for p in rs[0]),max(p[1] for p in rs[0])
def near(P,Q,lim):
    a,b=box(P),box(Q)
    if a[0]-b[2]>lim or b[0]-a[2]>lim or a[1]-b[3]>lim or b[1]-a[3]>lim: return False
    if inside(P[0][0],Q) or inside(Q[0][0],P): return True
    E=[(r[i-1],r[i]) for r in P for i in range(len(r))]; F=[(r[i-1],r[i]) for r in Q for i in range(len(r))]
    return any(cross(a,b,c,d) or min(seg(a,c,d),seg(b,c,d),seg(c,a,b),seg(d,a,b))<=lim for a,b in E for c,d in F)
def clip(r,x,y):
    for ax,at,keep in ((0,x,1),(0,x+1,-1),(1,y,1),(1,y+1,-1)):
        o=[]
        for i in range(len(r)):
            a,b=r[i-1],r[i]; ia,ib=(a[ax]-at)*keep>=0,(b[ax]-at)*keep>=0
            if ia!=ib: t=(at-a[ax])/(b[ax]-a[ax]); o.append((a[0]+t*(b[0]-a[0]),a[1]+t*(b[1]-a[1])))
            if ib: o.append(b)
        r=o
    return r
def groups(rs):  # a feature's rings as polygons: a positive ring starts one, a negative is a hole in it
    out=[]
    for r in rs:
        if area(r)>0: out.append([r])
        elif area(r)<0 and out: out[-1].append(r)
    return out
def stretch(rs,axis,v):  # the parts of the edge inside the footprint
    o=[a[1-axis]+(v-a[axis])*(b[1-axis]-a[1-axis])/(b[axis]-a[axis]) for a,b in ((r[i-1],r[i]) for r in rs for i in range(len(r))) if (a[axis]>v)!=(b[axis]>v)]
    o.sort(); return list(zip(o[::2],o[1::2]))
P=[]; aprons=[]; gates=[]; tiles=set()
for p in glob.glob(f'{folder}/{prefix}*.pbf'):
    x,y=map(int,os.path.basename(p)[len(prefix):-4].split('-')); tiles.add((x,y)); L=dict(mvt.layers(mvt.load(p)))
    G=lambda r:[(x+a,y+b) for a,b in r]; m=lambda rs:[[(a*M,b*M) for a,b in r] for r in rs]
    for f,t,g,rs in L.get('aeroway',[]):
        if t==3 and g.get('class')=='apron': aprons+=[m(q) for q in groups([G(r) for r in rs])]
        if t==1 and g.get('class')=='gate': gates+=[m([G(r)])[0][0] for r in rs]
    for f,t,g,rs in L.get('building',[]):
        if g.get('hide_3d') or g.get('render_min_height',0)>0 or g.get('render_height',0)>30: continue
        for q in groups([G(r) for r in rs]):
            r0=rs[0] and q[0][0]
            A=abs(area(clip(q[0],x,y)))-sum(abs(area(clip(h,x,y))) for h in q[1:])
            P.append(dict(t=(x,y),id=f,first=(round((r0[0]-x)*4096),round((r0[1]-y)*4096)),h=g.get('render_height'),m=m(q),A=A*M*M,
                          c={k:stretch([e for e in q],ax,v) for k,ax,v in (('W',0,x),('E',0,x+1),('N',1,y),('S',1,y+1))}))
up=list(range(len(P)))
def find(i):
    while up[i]!=i: up[i]=up[up[i]]; i=up[i]
    return i
at={}
for i,p in enumerate(P):
    for k,s in p['c'].items():
        if s: at.setdefault((p['t'],k),[]).append(i)
for ((x,y),k),v in at.items():
    if k not in 'ES': continue
    other=at.get(((x+1,y),'W') if k=='E' else ((x,y+1),'N'),[])
    for i in v:
        for j in other:
            a,b=P[i]['c'][k],P[j]['c']['W' if k=='E' else 'N']; o=sum(max(0,min(s[1],t[1])-max(s[0],t[0])) for s in a for t in b); L=lambda c:sum(s[1]-s[0] for s in c)
            if o>0 and o>0.5*min(L(a),L(b)) and P[i]['h']==P[j]['h']: up[find(i)]=find(j)
W={}
for i in range(len(P)): W.setdefault(find(i),[]).append(P[i])
for w in W.values():
    A=sum(p['A'] for p in w)
    if A<800 or not any(near(p['m'],a,20) for p in w for a in aprons): continue
    gate=any(inside(g,p['m']) or min(seg(g,r[i-1],r[i]) for r in p['m'] for i in range(len(r)))<=40 for p in w for g in gates)
    for p in w: print(*p['t'],p['id'],*p['first'],'Terminal' if gate else 'Hangar',round(A))
