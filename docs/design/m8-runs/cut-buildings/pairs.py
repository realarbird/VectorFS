# Buildings cut by an edge between two map tiles: do both halves take their looks from the same id and part?
import sys,os,glob,gzip,collections
sys.path.insert(0,__import__('os').path.join(__import__('os').path.dirname(__import__('os').path.abspath(__file__)),'..','airport-buildings'))
import mvt
root=sys.argv[1]
def raw(p):
    b=open(p,'rb').read()
    b=b[4+int.from_bytes(b[:4],'little'):]
    return gzip.decompress(b) if b[:2]==b'\x1f\x8b' else b
def area(r): return sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))
def parts(b):
    for name,feats in mvt.layers(b):
        if name!='building': continue
        for o,(fid,typ,tags,rings) in enumerate(feats):
            if typ!=3: continue
            n=-1
            for r in rings:
                if len(r)<3: continue
                if area(r)>0: n+=1; yield (fid,o,n,tags,r)
def cut(r,axis,at):
    c=[]
    for i in range(len(r)):
        a,b=r[i-1],r[i]
        if (a[axis]<at)!=(b[axis]<at):
            t=(at-a[axis])/(b[axis]-a[axis]); c.append(a[1-axis]+t*(b[1-axis]-a[1-axis]))
    c.sort(); return c
# An outline's area within its tile, as a share of the tile's.
def inside(r):
    for axis,at,sign in((0,0,1),(0,1,-1),(1,0,1),(1,1,-1)):
        o=[]
        for i in range(len(r)):
            p,q=r[i-1],r[i]; u,v=(p[axis]-at)*sign,(q[axis]-at)*sign
            if (u>=0)!=(v>=0):
                t=u/(u-v); o.append((p[0]+t*(q[0]-p[0]),p[1]+t*(q[1]-p[1])))
            if v>=0: o.append(q)
        r=o
        if not r: return 0
    return abs(area(r))/2
tiles={}
for p in glob.glob(root+'/14/*/*.vft'):
    x,y=int(p.split('/')[-2]),int(p.split('/')[-1][:-4]); tiles[x,y]=p
print(len(tiles),'tiles')
got={}
def load(k):
    if k not in got:
        try: got[k]=list(parts(raw(tiles[k])))
        except Exception as e: got[k]=None; print('unread',k,e)
    return got[k]
C=collections.Counter(); ex=[]
for (x,y) in sorted(tiles):
    for axis,n in((0,(x+1,y)),(1,(x,y+1))):
        if n not in tiles: continue
        A,B=load((x,y)),load(n)
        if A is None or B is None: continue
        C['edges']+=1
        a=[(cut(p[4],axis,1.0),p) for p in A]; b=[(cut(p[4],axis,0.0),p) for p in B]
        a=[q for q in a if q[0]]; b=[q for q in b if q[0]]
        used=set()
        for ca,pa in a:
            for j,(cb,pb) in enumerate(b):
                if j in used or len(ca)!=len(cb) or max(abs(u-v) for u,v in zip(ca,cb))>1.5/4096: continue
                used.add(j); C['pairs']+=1
                w=(ca[-1]-ca[0])
                if pa[0]==0: C['no id']+=1
                if pa[0]!=pb[0]: C['other id']+=1
                elif pa[2]!=pb[2]: C['same id, other part']+=1
                else: C['same']+=1
                if pa[3].get('render_height')!=pb[3].get('render_height'): C['other height']+=1
                if (pa[0],pa[2])!=(pb[0],pb[2]) and len(ex)<12: ex.append(((x,y),n,pa[:3],pb[:3],pa[3],pb[3]))
                break
            else: C['one half only']+=1
print(dict(C))
for e in ex: print(e)
