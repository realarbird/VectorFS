"""GN1 and GN3 (docs/design/m8-ground-pieces.md) from gates7.sh looks. usage: gn13.py FOLDER NAME..."""
import sys; F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read
mid=lambda v: sorted(v)[len(v)//2] if v else float("nan")
for n in sys.argv[2:]:
    r=read.Run(F+n+".tsv.gz"); fr=[f for f in r.all if f[0]!="before"]; print(f"== {n}: {len(fr)} frames")
    for i in range(1,11):
        ff=[f for f in fr if f[0]==f"look {i}"]; s=lambda k: sum(f[4].get(k,0) for f in ff); any_=lambda k: sum(f[4].get(k,0)>0 for f in ff)
        print(f"   look {i:2} ({'left' if i%2 else 'right'}): {len(ff):4} frames, {any_('waits'):3} wait, {any_('waits for one it had'):3} of them for a piece it had (most {max([f[4].get('waits for one it had',0) for f in ff] or [0]):.0f} at once); {s('nodes'):5.0f} pieces built; limit {mid([f[4].get('pieces room',0) for f in ff]):.0f}, in use at most {max([f[4].get('pieces in use',0) for f in ff] or [0]):.0f}")
    v=[(f[1],f[4]["pieces room"],f[0]) for f in fr if f[4].get("pieces room",0)>0]
    if v:
        i=1
        while i<len(v) and v[i][1]>=v[i-1][1]: i+=1
        worst=(0,)
        for a in range(i-1,len(v)):
            b=a
            while b<len(v) and v[b][0]-v[a][0]<=10:
                d=(v[a][1]-v[b][1])/v[a][1]
                if d>worst[0]: worst=(d,v[a][1],v[b][1],v[a][2])
                b+=1
        c=[f for f in fr if f[0]=="climbing"]
        print(f"   GN3: limit {min(x[1] for x in v):.0f} to {max(x[1] for x in v):.0f}; at most {100*worst[0]:.1f}% down within 10 s {worst[1:]}; the climb: {len(c)} frames, limit {c[0][4].get('pieces room',0):.0f} to {c[-1][4].get('pieces room',0):.0f}, {sum(f[4].get('nodes',0) for f in c):.0f} built, {sum(f[4].get('waits for one it had',0)>0 for f in c)} frames wait for a piece it had" if c else "   no climb")
