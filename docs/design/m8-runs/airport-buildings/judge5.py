"""Gates A10 to A12 of m8-airport-buildings.md, written before any airport was run on the third version.

judge4.py <out> <old builds> NAME=<folder of pbf tiles>:<prefix> ...
<out> is what airport_buildings_in_any_order_of_arrival wrote. <old builds> has a line "NAME builds" for the old
code, with the tiles one by one from the middle outwards.
A10: two halves of one part (same mapped height and base, over half the shorter's stretch of a shared edge), both
drawn as airport buildings: they differ where the height, wall, roof, facade or window share does. A half drawn as
one beside a half that isn't counts too. A roof is compared by its first triangle.

judge5.py is judge4.py with two faults put right after its run (run-5-sixteen.txt, 10 of 107):
- Two buildings may start at the same corner (Frankfurt has some, one outline mapped twice with two heights), and it took
  the first one's looks for both. Now the one whose height is the mapped one is taken, or for a mapped 5 m the one left.
- A half that lies wholly in the strip outside its own tile draws nothing there, so it has no looks. It isn't a pair.
A half with ground in its own tile that isn't drawn still counts, as "not drawn" where the game's own list (<folder>/NAME.game) has it.
"""
import sys,os,glob
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import mvt
out,old=sys.argv[1:3]; where=dict(a.split('=') for a in sys.argv[3:]); L=[l.split(' ',2) for l in open(out)]
old=dict(l.split() for l in open(old)); pairs=diff=wrong=0; new={}
def stretch(r,ax,v):
    o=sorted(a[1-ax]+(v-a[ax])*(b[1-ax]-a[1-ax])/(b[ax]-a[ax]) for a,b in ((r[i-1],r[i]) for i in range(len(r))) if (a[ax]>v)!=(b[ax]>v))
    return list(zip(o[::2],o[1::2]))
length=lambda c:sum(b-a for a,b in c)
def over(a,b):
    o=sum(max(0,min(s[1],t[1])-max(s[0],t[0])) for s in a for t in b); return o>0 and o>0.5*min(length(a),length(b))
for name,w in where.items():
    folder,prefix=w.split(':'); LISTED={(int(t[0]),int(t[1]),int(t[3]),int(t[4])) for t in map(str.split,open(f'{folder}/{name}.game'))}; looks={}; B={}; n=d=0
    for k,a,rest in L:
        if k=='piece' and a==name:
            x,y,px,py,look=rest.strip().split(' ',4); looks.setdefault(tuple(map(int,(x,y,px,py))),[]).append(look.split(' plant')[0])
    def own(r):  # the part's area inside its own tile
        for ax,at,keep in ((0,0,1),(0,1,-1),(1,0,1),(1,1,-1)):
            o=[]
            for i in range(len(r)):
                a,b=r[i-1],r[i]; ia,ib=(a[ax]-at)*keep>=0,(b[ax]-at)*keep>=0
                if ia!=ib: t=(at-a[ax])/(b[ax]-a[ax]); o.append((a[0]+t*(b[0]-a[0]),a[1]+t*(b[1]-a[1])))
                if ib: o.append(b)
            r=o
        return abs(sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r))))/2
    def look(at,h,twins):
        c=looks.get(at,[]); m=[l for l in c if abs(float(l.split()[1])-(h or 0))<0.01]
        if m: return m[0]
        rest=[l for l in c if not any(abs(float(l.split()[1])-(t or 0))<0.01 for t in twins)]
        return rest[0] if rest and h==5 else None
    for p in glob.glob(f'{folder}/{prefix}*.pbf'):
        x,y=map(int,os.path.basename(p)[len(prefix):-4].split('-')); B[(x,y)]=[]
        for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                B[(x,y)].append([r,(x,y,round(r[0][0]*4096),round(r[0][1]*4096)),(g.get('render_height'),g.get('render_min_height',0))])
        for v in B[(x,y)]: v.append([w[2][0] for w in B[(x,y)] if w[1]==v[1] and w[2][0]!=v[2][0]])
        for v in B[(x,y)]: v[1]=(look(v[1],v[2][0],v[3]) or 'not drawn' if v[1] in looks or v[1] in LISTED else None) if own(v[0])*4096*4096>1 else 'outside'
    for (x,y),v in B.items():
        for dx,dy,ax in ((1,0,0),(0,1,1)):
            for r,k,h,_ in v:
                a=stretch(r,ax,1.0)
                for q,m,j,_ in B.get((x+dx,y+dy),[]) if a else []:
                    if (k or m) and 'outside' not in (k,m) and h==j and over(a,stretch(q,ax,0.0)):
                        n+=1
                        if k!=m: d+=1; print('  differs',name,x,y,'EW' if ax==0 else 'NS',k,'|',m)
    O=[rest.strip() for k,a,rest in L if k=='order' and a==name]
    bad=[o for o in O if not o.endswith('wrong []')]; new[name]=int(O[0].split(' builds ')[1].split()[0])
    print(name,'pieces',sum(map(len,looks.values())),'| A10 pairs',n,'differ',d,'| A11 orders',len(O),'with a wrong tile',len(bad),'| A12 builds',old[name],'to',new[name])
    for o in bad: print('  wrong',o)
    pairs+=n; diff+=d; wrong+=len(bad)
o,n=sum(int(old[a]) for a in where),sum(new.values())
print(f'A10: {diff} of {pairs} differ (limit 0). A11: {wrong} orders with a wrong tile (limit 0). A12: {o} to {n}, {100*(n/o-1):.1f}% more (limit 10)')
