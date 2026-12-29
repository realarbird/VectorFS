import gzip
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"
def when(n):
    d={}
    for l in gzip.open(F+n+".tsv.gz","rt"):
        for w in ("launch KJAC","release;"):
            if w in l and w not in d: d[w]=float(l.split("\t")[2])
        if len(d)==2: break
    return d["release;"]-d["launch KJAC"]
for name,p,k in (("warm","gp7c-small-{i}-{b}",4),("cold","gp8-cold-{i}-{b}",3)):
    R={b:[when(p.format(i=i,b=b)) for i in range(1,k+1)] for b in ("4k","5k")}
    d=[y-x for x,y in zip(R["4k"],R["5k"])]; m=sum(d)/k; se=(sum((x-m)**2 for x in d)/(k-1)/k)**.5
    print(name,{b:[round(x,2) for x in v] for b,v in R.items()},"later by",[round(x,2) for x in d],"mean %.2f ± %.2f s"%(m,se))
