"""Everything a whole flight says for GP1-GP4, GN3-GN4 and KB5 (docs/design/m8-ground-pictures.md, m8-ground-pieces.md,
m8-kept-bounds.md). usage: all8.py FOLDER NAME...   (FOLDER holds NAME.tsv.gz, NAME.log and requests/NAME.txt; read.py beside it)"""
import re, sys
from collections import Counter
F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read
mid=lambda v: sorted(v)[len(v)//2] if v else float("nan")
def swing(fr,key,within=10.0):
    """The limit after its first rise: the rises, and the most it falls within ten seconds of any frame."""
    v=[(f[1],f[4][key]) for f in fr if key in f[4]]; v=[x for x in v if x[1]>0]
    i=1
    while i<len(v) and v[i][1]>=v[i-1][1]: i+=1
    first=i; rises=0; worst=(0.0,0,0,0); last=v[max(0,first-1)][1]
    for a in range(max(0,first-1),len(v)):
        if a and v[a][1]>v[a-1][1]: rises+=1
        b=a
        while b<len(v) and v[b][0]-v[a][0]<=within:
            fall=(v[a][1]-v[b][1])/v[a][1]
            if fall>worst[0]: worst=(fall,v[a][1],v[b][1],v[a][0])
            b+=1
    return min(x[1] for x in v),max(x[1] for x in v),rises,worst
for n in sys.argv[2:]:
    r=read.Run(F+n+".tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); seat=next((f[1]-rel for f in r.all if "view: seat" in f[5]),95)
    w=[f for f in r.all if f[0]=="standing" and 50<=f[1]-rel<seat-1]; a=lambda k: sum(f[4].get(k,0) for f in w)
    K=[l.split()[1] for l in open(F+"requests/"+n+".txt")]; c=Counter(K)
    print(f"== {n}: {len(r.all)} frames")
    print(f"   GP1: {len(K)} asked, {len(c)} different, {100*(len(K)/len(c)-1):.1f}% over")
    print(f"   GP2: {w[-1][1]-w[0][1]:.0f} s standing, {a('pictures first asked for'):.0f} pictures asked for, {a('pictures'):.0f} came, {a('nodes'):.0f} pieces built; heights asked {a('heights first asked for'):.0f}")
    fr=[f for f in r.all if f[1]>=rel]
    print(f"   GP3: heights first asked for {sum(f[4].get('heights first asked for',0) for f in r.all):.0f}, land cover that came {sum(f[4].get('covers',0) for f in r.all):.0f}, in the whole run")
    L=[l for l in open(F+n+".log") if l.startswith("card:")]
    g=lambda k: max((int(m.group(2)),int(m.group(1))) for l in L for m in [re.search(k+r" (\d+): (\d+) MB",l)] if m)
    use=max(int(re.match(r"card: (\d+) MB in use, (\d+)",l).group(1)) for l in L); took=max(int(re.match(r"card: (\d+) MB in use, (\d+)",l).group(2)) for l in L)
    print(f"   GP4, GN4: pictures {g('terrain imagery')}, pieces {g('terrain node')} (MB, how many); {use} MB in use and {took} taken at most, {len(L)} reports")
    for k in ("pieces room","pieces kept","pieces in use"):
        v=[f[4][k] for f in fr if k in f[4]]
        if v: print(f"   {k}: {min(v):.0f} to {max(v):.0f}, {mid(v):.0f} in the middle")
    if any("pieces room" in f[4] for f in fr):
        lo,hi,rises,(fall,x,y,t)=swing(r.all,"pieces room"); print(f"   GN3: limit {lo:.0f} to {hi:.0f}, {rises} frames of rising after the first rise, at most {100*fall:.1f}% down within 10 s ({x:.0f} to {y:.0f})")
    if any("wide asked" in f[4] for f in fr):
        s=lambda k,ff: [f[4].get(k,0) for f in ff]
        e=s("wide emptied",r.all); print(f"   KB5: the map emptied {sum(e):.0f} times in the whole run, {sum(s('wide emptied',fr)):.0f} after the start; asked a frame {mid(s('wide asked',fr)):.0f} in the middle, {max(s('wide asked',fr)):.0f} at most; worked out {mid(s('wide worked out',fr)):.0f} and {max(s('wide worked out',fr)):.0f}")
        for p in ("standing","taking off","to the city","over the city"):
            ff=[f for f in fr if f[0]==p]; print(f"        {p}: {len(ff)} frames, emptied {sum(s('wide emptied',ff)):.0f}, asked {mid(s('wide asked',ff)):.0f}, worked out {mid(s('wide worked out',ff)):.0f}")
