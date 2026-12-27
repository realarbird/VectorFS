# Gates D2 and D3 of m8-cut-buildings.md: full.py TILES FIRST BOTH, the dumps with the first rule alone and
# with both. The ground each full tile draws is its drawn outlines' area, holes left in, within the tile.
import os,sys
here=os.path.dirname(os.path.abspath(__file__))
src=open(os.path.join(here,'judge.py')).read()
exec(src[:src.index("names=(")].replace("os.path.abspath(__file__)","os.path.join(here,'judge.py')"))
(a,ta,_),(b,tb,_)=old,new
by=lambda d:{k:sorted((q[2:],v['id']) for q,v in items) for k,items in group(d).items()}
def group(d):
    g=collections.defaultdict(list)
    for q,v in d.items(): g[q[:2]].append((q,v))
    return g
A,B=by(a),by(b)
other=[k for k in ta if not ta[k][1] and (A.get(k)!=B.get(k) or ta[k]!=tb[k])]
print('D2 tiles not full:',sum(not t[1] for t in ta.values()),'; other than with the first rule alone:',other[:5])
rows=[]
for k in ta:
    if not ta[k][1]: continue
    ground={(p[1],p[2]):inside(p[4]) for p in load(k)}
    u,v=(sum(ground[q] for q,_ in d.get(k,[])) for d in(A,B)); rows.append((v/u-1,k,ta[k][1],tb[k][1]))
rows.sort()
print('D3 full tiles:',len(rows),'; ground drawn, change: mean %+.3f%%, worst %+.3f%% at %s, best %+.3f%%'%(100*sum(r[0] for r in rows)/len(rows),100*rows[0][0],rows[0][1],100*rows[-1][0]))
print('   under -1%:',[(r[1],'%.2f%%'%(100*r[0])) for r in rows if r[0]<-.01],'; under -0.5%:',sum(r[0]<-.005 for r in rows))
print('left out, all:',sum(r[2] for r in rows),'then',sum(r[3] for r in rows),'; triangles',sum(t[0] for t in ta.values()),'then',sum(t[0] for t in tb.values()))
