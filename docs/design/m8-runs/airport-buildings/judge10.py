"""Gates C1, C3, C4 and C9 to C11 of m8-full-tiles.md ("The review, and a second rule"): judge10.py <old folder> <new folder> NAME ...,
written before any run. As judge7.py, with the lines' last two numbers: the height a part starts at and its top's. The rank is worked out here
from the lines: ground times top, and at least that of any part whose box has its middle in this one's box and that starts higher."""
import sys
CAP=131072; ROOM=CAP-8192; A,B=sys.argv[1:3]; bad=dict(C1=0,C3=0,C4=0,C9=0,C10=0); total=[0]*4; tall=[]; guard=0
def meshes(p): return {tuple(l.split()[1:3]):l for l in open(p) if l.startswith('tile')}
def full(p):
    M={}; P={}
    for l in open(p):
        w=l.split(); k=(w[1],w[2])
        if w[0]=='mesh':
            r=w[3:]; v={}; i=0
            while i<len(r):
                j=i+1
                while j<len(r) and r[j].isdigit(): j+=1
                v[r[i]]=[int(x) for x in r[i+1:j]]; i=j
            M[k]=v
        else: P.setdefault(k,[]).append(dict(d=w[0]=='d',id=w[3],a=float(w[4]),b=[int(x) for x in w[5:9]],lo=float(w[9]) if len(w)>9 else 0,h=float(w[10]) if len(w)>9 else 0))
    return M,P
for n in sys.argv[3:]:
    mo,mn=meshes(f'{A}/mesh-old-{n}.txt'),meshes(f'{B}/mesh-new-{n}.txt'); (Mo,Po),(Mn,Pn)=full(f'{A}/full-old-{n}.txt'),full(f'{B}/full-new-{n}.txt')
    assert mo.keys()==mn.keys()==Mo.keys()==Mn.keys(); same=0
    for k in mo:
        o,a=Mo[k],Mn[k]; fits=o['limited'][0]==0 and o['buildings'][0]<=ROOM
        if fits:
            same+=1
            if mo[k]!=mn[k]: bad['C1']+=1; print('C1',n,k,'differs')
        if a['triangles'][0]>CAP: bad['C4']+=1; print('C4',n,k,a['triangles'])
        for f in ('water','piers','decks'):
            if not fits and a[f][0]!=a[f][1]: bad['C3']+=1; print('C3',n,k,f,a[f])
        if fits: continue
        P=Pn[k]; own=[p['a']*p['h'] for p in P]; rank=own[:]; hang=0
        for i,u in enumerate(P):
            if u['lo']<=0: continue
            x,y=(u['b'][0]+u['b'][2])/2,(u['b'][1]+u['b'][3])/2
            under=[j for j,q in enumerate(P) if q['lo']<u['lo'] and q['b'][0]<=x<=q['b'][2] and q['b'][1]<=y<=q['b'][3]]
            for j in under: rank[j]=max(rank[j],own[i])
            if u['d'] and under and not any(P[j]['d'] for j in under): hang+=1; print('C10',n,k,u['id'],'hangs')
        bad['C10']+=hang
        out=[i for i,p in enumerate(P) if not p['d']]; drawn=[i for i,p in enumerate(P) if p['d']]
        worst=max((rank[i] for i in out),default=0); least=min(rank[i] for i in drawn)
        if worst>least*(1+1e-6): bad['C9']+=1; print('C9',n,k,'left out',worst,'drawn',least)
        # Without the rule for what stands on what, the same number left out by their own size alone: how many would hang.
        gone=set(sorted(range(len(P)),key=lambda i:own[i])[:len(out)]); would=0
        for i,u in enumerate(P):
            if u['lo']<=0 or i in gone: continue
            x,y=(u['b'][0]+u['b'][2])/2,(u['b'][1]+u['b'][3])/2
            under=[j for j,q in enumerate(P) if q['lo']<u['lo'] and q['b'][0]<=x<=q['b'][2] and q['b'][1]<=y<=q['b'][3]]
            would+=bool(under) and all(j in gone for j in under)
        guard+=would
        old=[p for p in Po.get(k,[]) if not p['d']]; g=lambda v:sum(p['a'] for p in v); all_=g(P); out=[P[i] for i in out]
        high=sum(p['h']>=20 for p in out)
        if k[1]=='Near': total[0]+=1; total[1]+=len(old); total[2]+=len(out); total[3]+=high; tall.append((n,len(out),high,k[0]))
        print(f"{n} {k[0]} {k[1]}: left out {len(old)} then {len(out)} of {len(P)}, {100*g(old)/all_:.0f}% then {100*g(out)/all_:.0f}% of the ground, {100*sum(p['a']*p['h'] for p in out)/sum(own):.1f}% of the volume; of 20 m or more {high}, "
              f"of 50 {sum(p['h']>=50 for p in out)}, tallest {max([p['h'] for p in out] or [0]):.0f} m, biggest {max([p['a'] for p in out] or [0]):.0f} m²; hanging {hang}, and {would} by their own size alone; triangles {a['triangles'][0]}")
    print(n,'meshes',len(mo),'that fit',same)
five=sorted((t for t in tall if t[0]=='SBSP'),key=lambda t:-t[1])[:5]
print('full tiles up close',total[0],'| left out',total[1],'then',total[2],'| of 20 m or more',total[3],'| would hang without the rule for it, up close and far off',guard)
print('exceptions (limit 0 each):',bad,'| C11, São Paulo\'s five fullest (limit 100):',sum(t[2] for t in five),[t[3] for t in five])
