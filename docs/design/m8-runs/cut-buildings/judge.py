# Gates C1 to C3 of m8-cut-buildings.md: judge.py TILES OLD NEW, the tiles' folder (…/<version>) and the
# two versions' dumps (dump_every_buildings_looks).
import sys,os,collections,io,contextlib
here=os.path.dirname(os.path.abspath(__file__))
src=open(os.path.join(here,'pairs.py')).read(); src=src[:src.index("tiles={}")]
src=src.replace("__file__",repr(os.path.join(here,'pairs.py')))
exec(src)
tiles={}
for p in glob.glob(root+'/14/*/*.vft'):
    x,y=int(p.split('/')[-2]),int(p.split('/')[-1][:-4]); tiles[x,y]=p
def dump(p):
    b,t={},{}
    for l in open(p):
        w=l.split()
        if w[0]=='b': b[tuple(map(int,w[1:5]))]=dict(air=w[5]=='true',n=int(w[6]),id=w[7],looks=tuple(w[8:13]))
        elif w[0]=='tile': t[int(w[1]),int(w[2])]=(int(w[4]),int(w[6]))
        elif w[0]=='took': took=int(w[1])
    return b,t,took
old,new=dump(sys.argv[2]),dump(sys.argv[3])
got={}
def load(k):
    if k not in got: got[k]=list(parts(raw(tiles[k])))
    return got[k]
names=('pitched','roof','wall','facade','windows')
res={'old':collections.Counter(),'new':collections.Counter()}; miss=collections.Counter(); show=[]
for (x,y) in sorted(tiles):
    for axis,n in((0,(x+1,y)),(1,(x,y+1))):
        if n not in tiles: continue
        a=[(cut(p[4],axis,1.0),p) for p in load((x,y))]; b=[(cut(p[4],axis,0.0),p) for p in load(n)]
        a=[q for q in a if q[0]]; b=[q for q in b if q[0]]; used=set()
        for ca,pa in a:
            for j,(cb,pb) in enumerate(b):
                if j in used or len(ca)!=len(cb) or max(abs(u-v) for u,v in zip(ca,cb))>1.5/4096: continue
                used.add(j)
                for name,d in(('old',old[0]),('new',new[0])):
                    p,q=d.get((x,y,pa[1],pa[2])),d.get((*n,pb[1],pb[2])); c=res[name]
                    if p is None and q is None: c['drawn by neither']+=1; continue
                    if p is None or q is None: c['drawn by one']+=1; continue
                    if p['air'] or q['air']: c['airport']+=1; continue
                    c['pairs']+=1
                    if p['looks']==q['looks']: c['agree']+=1
                    else:
                        for k,u,v in zip(names,p['looks'],q['looks']):
                            if u!=v: c['other '+k]+=1
                        if name=='new': show.append(((x,y),n,pa[1:3],pb[1:3],p['looks'],q['looks']))
                break
for k,c in res.items(): print(k,dict(c),'C1 %.2f%%'%(100*c['agree']/c['pairs']))
for e in show[:12]: print('  ',e)
crossed=set()
for k in tiles:
    for p in load(k):
        for axis in(0,1):
            v=[q[axis] for q in p[4]]
            if any(min(v)<at<=max(v) for at in(0.0,1.0)): crossed.add((*k,p[1],p[2]))
same=other=0; only=[]; gone=collections.Counter()
for k in old[0].keys()|new[0].keys():
    p,q=old[0].get(k),new[0].get(k)
    if k in crossed and not (p or q)['air']: continue
    if p and q and p['id']==q['id']: same+=1
    elif not (p and q): gone['only '+('old' if p else 'new')]+=1
    else: other+=1; only.append(k)
print('C2 not cut or an airport\'s, drawn by both:',same,'the same,',other,'other',only[:5],'; drawn by one version:',dict(gone))
a,b=sum(t[0] for t in old[1].values()),sum(t[0] for t in new[1].values())
more=[k for k in new[1] if new[1][k][1]>old[1][k][1]]
print('C3 triangles',a,b,'%+.3f%%'%(100*(b-a)/a),'left out',sum(t[1] for t in old[1].values()),sum(t[1] for t in new[1].values()),'tiles leaving out more',more[:5])
print('   by how many:',collections.Counter(new[1][k][1]-old[1][k][1] for k in new[1]))
print('took',old[2],new[2])
