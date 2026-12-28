"""Rules 2 and 3 of m8-runways-beside.md for all of the table's runways, by Overture's copy of OpenStreetMap's. No picture is looked at."""
import json,math,struct,collections,sys
S='WORK/'
SIX={'KJFK','KLGA','KEWR','KBOS','KSFO','KLAX'} if False else set()
def line(h):
    b=bytes.fromhex(h); e='<' if b[0]==1 else '>'
    if struct.unpack(e+'I',b[1:5])[0]!=2: return None
    n=struct.unpack(e+'I',b[5:9])[0]; v=struct.unpack(e+'%dd'%(2*n),b[9:9+16*n]); return list(zip(v[1::2],v[0::2]))
theirs={}; areas=0
for l in open(S+'side/overture/runways.jsonl'):
    r=json.loads(l); g=line(r['geometry'])
    w=next((s['record_id'].split('@')[0] for s in r['sources'] if (s.get('record_id') or '')[:1] in 'wr'),r['id'])
    if not g: areas+=1; continue
    theirs[w]=(g,dict(r['source_tags'] or []))
print(len(theirs),'lines and',areas,'areas')
grid=collections.defaultdict(list)
cell=lambda la,lo:(math.floor(la/.05),math.floor(lo/.05))
for w,(g,t) in theirs.items():
    grid[cell((g[0][0]+g[-1][0])/2,(g[0][1]+g[-1][1])/2)].append(w)
def m(a,o): return ((a[0]-o[0])*110574+ (a[0]-o[0])*1118*math.sin(math.radians(o[0]))**2,(a[1]-o[1])*111320*math.cos(math.radians(o[0])))
def dist(a,b): return math.hypot(a[0]-b[0],a[1]-b[1])
def num(ref): return {x.strip().upper().lstrip('0') for x in (ref or '').replace('-','/').split('/')}
ours=[]
for l in open(S+'table.tsv'):
    f=l.rstrip('\n').split('\t'); ours.append((f[0],f[1],[int(x)/1e7 for x in f[2:6]],int(f[8])/10,f[11]))
def fits(r):
    k,n,(a1,o1,a2,o2),width,_=r; o=((a1+a2)/2,(o1+o2)/2); a,b=m((a1,o1),o),m((a2,o2),o); L=dist(a,b); out=[]
    c=cell(*o); wide=max(1,math.ceil(1500/(111320*.05*max(.05,math.cos(math.radians(o[0]))))))
    for i in range(-1,2):
        for j in range(-wide,wide+1):
            for w in grid.get((c[0]+i,c[1]+j),()):
                g,t=theirs[w]; p,q=m(g[0],o),m(g[-1],o)
                if dist(p,a)+dist(q,b)>dist(q,a)+dist(p,b): p,q=q,p
                l=dist(p,q)
                if l==0: continue
                turn=abs((math.degrees(math.atan2(q[1]-p[1],q[0]-p[0])-math.atan2(b[1]-a[1],b[0]-a[0]))+180)%360-180)
                mid=((p[0]+q[0])/2,(p[1]+q[1])/2); far=math.hypot(*mid)
                if turn<=10 and .55<=l/L<=1.6 and far<=1500:
                    s=abs((b[0]-a[0])*(mid[1]-a[1])-(b[1]-a[1])*(mid[0]-a[0]))/L
                    out.append((w,far,s,turn,l/L,t.get('ref'),t.get('area')))
    return out,L
F=[fits(r) for r in ours]
taken=collections.defaultdict(list)
for i,(fs,_) in enumerate(F):
    for f in fs: taken[f[0]].append((f[1],i))
why=collections.Counter(); far=[]
rows=open(S+'side/count.tsv','w')
for i,(r,(fs,L)) in enumerate(zip(ours,F)):
    f=None
    if not fs: w='none fits'
    else:
        same=[x for x in fs if num(x[5])==num(r[1])]
        if len(fs)==1: f=fs[0]
        elif len(same)==1: f=same[0]
        w=None if f else 'several fit'
        if f and any(j!=i and d<=f[1]+15 for d,j in taken[f[0]]): w='another of ours fits it as well'
    if f and not w:
        w='off to the side' if f[2]>max(15,r[3]/2) or f[3]>=2 else 'near enough'
        far.append((f[2],f[3],r))
    why[w]+=1
    rows.write('\t'.join(map(str,(r[0],r[1],w,*(('%.1f'%f[1],'%.1f'%f[2],'%.2f'%f[3],'%.3f'%f[4],f[0]) if f else ('','','','',''))))) +'\n')
print(why); s=sorted(x[0] for x in far)
print('to the side, m: half',s[len(s)//2],'90%',s[int(.9*len(s))],'over 15',sum(x>15 for x in s),'over 30',sum(x>30 for x in s),'over 100',sum(x>100 for x in s))
print('airports off',len({x[2][0] for x in far if x[0]>max(15,x[2][3]/2)}),'over 30 m',len({x[2][0] for x in far if x[0]>30}))
