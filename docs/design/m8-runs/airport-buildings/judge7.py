"""Gates C1 to C4 of m8-full-tiles.md: judge7.py <folder> NAME ..., written before any run.

Reads <folder>/mesh-old-NAME.txt and mesh-new-NAME.txt (dump_the_cached_tiles_meshes) and full-old-NAME.txt and
full-new-NAME.txt (list_what_the_cached_tiles_leave_out), of the code before and after."""
import sys
CAP=131072; ROOM=CAP-8192; S=sys.argv[1]; bad=dict(C1=0,C2=0,C3=0,C4=0); total=[0,0,0,0,0.,0.]
def meshes(p): return {tuple(l.split()[1:3]):l for l in open(p) if l.startswith('tile')}
def full(p):
    M={}; D={}; O={}
    for l in open(p):
        w=l.split(); k=(w[1],w[2])
        if w[0]=='mesh':
            r=w[3:]; v={}; i=0
            while i<len(r):
                j=i+1
                while j<len(r) and r[j].isdigit(): j+=1
                v[r[i]]=[int(x) for x in r[i+1:j]]; i=j
            M[k]=v
        else: (D if w[0]=='d' else O).setdefault(k,[]).append((float(w[4]),w[3],*map(int,w[5:9])))
    return M,D,O
def halves(D,O):
    """Buildings left out in one tile and drawn in the one over an edge they cross: a box over the edge in both, with the same ends along it to 4 of the tile's 4 096ths."""
    n=0
    for k,o in O.items():
        if k[1]!='Near': continue
        x,y=map(int,k[0].split('-'))
        for dx,dy in ((-1,0),(1,0),(0,-1),(0,1)):
            c,e=(0,1) if dx else (1,0); over=lambda b,s: b[c]<0 if s<0 else b[c+2]>4096; s=dx+dy
            near={}
            for b in D.get((f'{x+dx}-{y+dy}','Near'),[]):
                if over(b[2:],-s): near.setdefault(b[2+e]//8,[]).append(b[2:])
            for b in o:
                b=b[2:]
                if over(b,s) and any(abs(b[e]-a[e])<=4 and abs(b[e+2]-a[e+2])<=4 for q in (-1,0,1) for a in near.get(b[e]//8+q,[])): n+=1
    return n
for n in sys.argv[2:]:
    mo,mn=meshes(f'{S}/mesh-old-{n}.txt'),meshes(f'{S}/mesh-new-{n}.txt'); (Mo,Do,Oo),(Mn,Dn,On)=full(f'{S}/full-old-{n}.txt'),full(f'{S}/full-new-{n}.txt')
    assert mo.keys()==mn.keys()==Mo.keys()==Mn.keys(); same=0
    for k in mo:
        o,a=Mo[k],Mn[k]; fits=o['limited'][0]==0 and o['buildings'][0]<=ROOM
        if fits:
            same+=1
            if mo[k]!=mn[k]: bad['C1']+=1; print('C1',n,k,'differs')
        if a['triangles'][0]>CAP: bad['C4']+=1; print('C4',n,k,a['triangles'])
        if fits: continue
        out,drawn=On.get(k,[]),Dn.get(k,[]); worst=max((v[0] for v in out),default=0); least=min(v[0] for v in drawn)
        if worst>least*(1+1e-9): bad['C2']+=1; print('C2',n,k,'left out',max(out),'drawn',min(drawn))
        for f in ('water','piers','decks'):
            if a[f][0]!=a[f][1]: bad['C3']+=1; print('C3',n,k,f,a[f])
        old=Oo.get(k,[]); g=lambda v:sum(x[0] for x in v); all_=g(old)+g(Do[k])
        if k[1]=='Near': total[0]+=1; total[1]+=len(old); total[2]+=len(out); total[4]+=g(old); total[5]+=g(out)
        print(f"{n} {k[0]} {k[1]}: left out {len(old)} then {len(out)} of {len(old)+len(Do[k])}, {100*g(old)/all_:.0f}% then {100*g(out)/all_:.0f}% of the ground built on, "
              f"biggest {max([v[0] for v in old] or [0]):.0f} then {worst:.0f} m², smallest drawn {least:.0f} m²; water {o['water'][0]} then {a['water'][0]} of {a['water'][1]}, decks {o['decks'][0]} then {a['decks'][0]} of {a['decks'][1]}, "
              f"piers {o['piers'][0]} then {a['piers'][0]} of {a['piers'][1]}, quay walls {o['quays'][0]} then {a['quays'][0]} ({a['quays'][1]} bare); triangles {o['triangles'][0]} then {a['triangles'][0]}")
    h=halves(Do,Oo),halves(Dn,On)
    print(n,'meshes',len(mo),'that fit',same,'| drawn on one side of an edge only, left out for room on the other:',h[0],'then',h[1])
print('full tiles up close',total[0],'| buildings left out',total[1],'then',total[2],f'| ground {total[4]/1e6:.2f} then {total[5]/1e6:.2f} km²')
print('exceptions (limit 0 each):',bad)
