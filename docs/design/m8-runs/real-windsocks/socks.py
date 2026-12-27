import json,csv,math,sys,collections
S='/tmp/claude-0/s/087324459038/scratchpad/dl-socks/'
E=json.load(open(S+'world.json'))['elements']; R=collections.defaultdict(list); U={}
for a,u,*v in csv.reader(open(S+'rwy.csv')): v=[float(x) for x in v]; R[a].append(v); U[a]=u=='true'
grid=collections.defaultdict(list)
for a,rs in R.items():
    for r in rs:
        for la,lo in ((r[0],r[1]),(r[2],r[3]),((r[0]+r[2])/2,(r[1]+r[3])/2)): grid[(math.floor(la*10),math.floor(lo*10))].append((a,r))
def dist(p,r):
    k=111320.; c=math.cos(math.radians(p[0])); f=lambda la,lo:((lo-p[1])*k*c,(la-p[0])*k)
    ax,ay=f(r[0],r[1]); bx,by=f(r[2],r[3]); dx,dy=bx-ax,by-ay; L=dx*dx+dy*dy or 1; t=max(0,min(1,-(ax*dx+ay*dy)/L)); return math.hypot(ax+t*dx,ay+t*dy)
near=collections.defaultdict(list); far=0; tags=collections.Counter(); d=[]
for e in E:
    p=(e['lat'],e['lon']); best=None
    gy,gx=math.floor(p[0]*10),math.floor(p[1]*10)
    for y in (-1,0,1):
        for x in (-1,0,1):
            for a,r in grid.get((gy+y,gx+x),()):
                q=dist(p,r)
                if best is None or q<best[0]: best=(q,a,r)
    if best is None or best[0]>1000: far+=1; continue
    d.append(best[0]); near[best[1]].append((e['id'],p,best[0],best[2][4],e['tags']))
    for k,v in e['tags'].items(): tags[k if k in('ele','source','name','description','note','ref') else k+'='+v]+=1
print('nodes',len(E),'within 1 km of a runway',len(d),'at',len(near),'airports of',len(R),'| farther or no airport here',far)
d.sort(); print('distance to the middle line, m: tenths',[round(d[len(d)*i//10]) for i in range(10)],'max',round(d[-1]))
on=[(a,i,round(q,1),w) for a,v in near.items() for i,p,q,w,t in v if q<w/2+5]; print('on a runway or within 5 m of its edge',len(on),on[:12])
n=collections.Counter(len(v) for v in near.values()); print('windsocks at one airport',sorted(n.items()))
print('lit airports among them',sum(not U[a] for a in near)); print(tags.most_common(25))
for a in ('KBOS','KJFK','KLAX','EGLL','RJTT','KJAC','KSFO','KORD','EDDF','EHAM','KBVY','LFPG','WSSS','OMDB'): print(a,[(i,round(q)) for i,p,q,w,t in near.get(a,[])])
us=[a for a in R if a[0]=='K']; print('US K codes',len(us),'with',sum(a in near for a in us)); long=[a for a,r in R.items() if max(dist((x[0],x[1]),[x[2],x[3],x[2],x[3]]) for x in r)>1800]; print('with a runway over 1 800 m',len(long),'with',sum(a in near for a in long))
