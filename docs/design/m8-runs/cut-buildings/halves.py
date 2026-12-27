# Which cut buildings only one tile draws, or neither, and whether the tile without it is full: halves.py
# TILES OLD NEW, as judge.py takes them; it reads the last.
import os
here=os.path.dirname(os.path.abspath(__file__))
import sys,collections
src=open(os.path.join(here,'judge.py')).read()
src=src[:src.index("names=(")].replace("here=os.path.dirname(os.path.abspath(__file__))",'')
exec(src)
b,t,_=new; C=collections.Counter(); per=collections.Counter(); cutn=collections.Counter()
for (x,y) in sorted(tiles):
    for axis,n in((0,(x+1,y)),(1,(x,y+1))):
        if n not in tiles: continue
        A=[(cut(p[4],axis,1.0),p) for p in load((x,y))]; B=[(cut(p[4],axis,0.0),p) for p in load(n)]
        A=[q for q in A if q[0]]; B=[q for q in B if q[0]]; used=set()
        for ca,pa in A:
            for j,(cb,pb) in enumerate(B):
                if j in used or len(ca)!=len(cb) or max(abs(u-v) for u,v in zip(ca,cb))>1.5/4096: continue
                used.add(j)
                p,q=b.get((x,y,pa[1],pa[2])),b.get((*n,pb[1],pb[2]))
                for k in((x,y),n): cutn[k]+=1
                miss=[k for k,v in(((x,y),p),(n,q)) if v is None]
                if len(miss)==1:
                    own=pa if miss[0]==(x,y) else pb; mine=(own[1],own[2])
                    why='hidden by the map' if own[3].get('hide_3d') else 'with nothing of it' if inside(own[4])*4096**2<1 else 'with some of it'
                    C['one: the tile without it '+('is full' if t[miss[0]][1] else 'has room')+', '+why]+=1
                    per[miss[0]]+=1
                elif miss: C['neither: '+str(sum(t[k][1]>0 for k in miss))+' full']+=1
                break
print(C); full=[k for k in t if t[k][1]]; print(len(full),'full tiles of',len(t)); print('half buildings a full tile, most',per.most_common(5))
f=[cutn[k] for k in full]; print('cut buildings a full tile: mean',sum(f)/len(f),'most',max(f)); print('left out a full tile, mean',sum(t[k][1] for k in full)/len(full))
