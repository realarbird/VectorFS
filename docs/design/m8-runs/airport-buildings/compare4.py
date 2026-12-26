"""Gates B1 and B3 of m8-refused-outlines.md: compare4.py <folder> NAME ..., written before any run.

Reads <folder>/out-before-NAME.txt and out-after-NAME.txt (dump_the_cached_tiles_meshes, every tile's triangles too)."""
import sys
from collections import Counter
S=sys.argv[1]; wrong=more=grown=0
def read(p):
    tiles={}; tri={}
    for l in open(p):
        w=l.split()
        if w[0]=='tile': tiles[(w[1],w[2])]=dict(zip(w[3::2],w[4::2]))
        else: tri.setdefault(w[1],Counter())[w[2]]+=1
    return tiles,tri
for n in sys.argv[2:]:
    (o,ot),(a,at)=read(f'{S}/out-before-{n}.txt'),read(f'{S}/out-after-{n}.txt'); assert o.keys()==a.keys()
    changed=[k for k in o if o[k]!=a[k]]; gained=[k for k in o if int(a[k]['parts'])>int(o[k]['parts'])]
    odd=[k for k in changed if k not in gained]                        # changed with no building gained
    lost={k[0]:sum((ot[k[0]]-at.get(k[0],Counter())).values()) for k in gained if k[1]=='Near'}
    other=[(k,f) for k in gained for f in ('lamps','trees','roads') if o[k][f]!=a[k][f]]
    lim=[k for k in o if int(a[k]['limited'])>int(o[k]['limited'])]
    wrong+=len(odd)+sum(lost.values())+len(other); more+=len(lim); g=sum(int(a[k]['parts'])-int(o[k]['parts']) for k in gained if k[1]=='Near'); grown+=g
    print(n,'meshes',len(o),'changed',len(changed),'| buildings gained',g,'| changed without one',odd,'| old triangles gone',{k:v for k,v in lost.items() if v},'| lamps, trees or roads changed',other,'| more limited',lim)
print(f'B1: {wrong} exceptions (limit 0). B3: {more} meshes with more left out (limit 0). Buildings gained: {grown}')
