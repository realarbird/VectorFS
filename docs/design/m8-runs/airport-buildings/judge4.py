"""Gates A10 to A12 of m8-airport-buildings.md, written before any airport was run on the third version.

judge4.py <out> <old builds> NAME=<folder of pbf tiles>:<prefix> ...
<out> is what airport_buildings_in_any_order_of_arrival wrote. <old builds> has a line "NAME builds" for the old
code, with the tiles one by one from the middle outwards.
A10: two halves of one part (same mapped height and base, over half the shorter's stretch of a shared edge), both
drawn as airport buildings: they differ where the height, wall, roof, facade or window share does. A half drawn as
one beside a half that isn't counts too. A roof is compared by its first triangle.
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
    folder,prefix=w.split(':'); looks={}; B={}; n=d=0
    for k,a,rest in L:
        if k=='piece' and a==name:
            x,y,px,py,look=rest.strip().split(' ',4); looks.setdefault(tuple(map(int,(x,y,px,py))),[]).append(look.split(' plant')[0])
    for p in glob.glob(f'{folder}/{prefix}*.pbf'):
        x,y=map(int,os.path.basename(p)[len(prefix):-4].split('-')); B[(x,y)]=[]
        for f,t,g,rs in dict(mvt.layers(mvt.load(p))).get('building',[]):
            if g.get('hide_3d'): continue
            for r in rs:
                if sum(r[i-1][0]*r[i][1]-r[i][0]*r[i-1][1] for i in range(len(r)))<=0: continue
                B[(x,y)].append((r,looks.get((x,y,round(r[0][0]*4096),round(r[0][1]*4096)),[None])[0],(g.get('render_height'),g.get('render_min_height',0))))
    for (x,y),v in B.items():
        for dx,dy,ax in ((1,0,0),(0,1,1)):
            for r,k,h in v:
                a=stretch(r,ax,1.0)
                for q,m,j in B.get((x+dx,y+dy),[]) if a else []:
                    if (k or m) and h==j and over(a,stretch(q,ax,0.0)):
                        n+=1
                        if k!=m: d+=1; print('  differs',name,x,y,'EW' if ax==0 else 'NS',k,'|',m)
    O=[rest.strip() for k,a,rest in L if k=='order' and a==name]
    bad=[o for o in O if not o.endswith('wrong []')]; new[name]=int(O[0].split(' builds ')[1].split()[0])
    print(name,'pieces',sum(map(len,looks.values())),'| A10 pairs',n,'differ',d,'| A11 orders',len(O),'with a wrong tile',len(bad),'| A12 builds',old[name],'to',new[name])
    for o in bad: print('  wrong',o)
    pairs+=n; diff+=d; wrong+=len(bad)
o,n=sum(int(old[a]) for a in where),sum(new.values())
print(f'A10: {diff} of {pairs} differ (limit 0). A11: {wrong} orders with a wrong tile (limit 0). A12: {o} to {n}, {100*(n/o-1):.1f}% more (limit 10)')
