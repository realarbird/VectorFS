import sys; S=sys.argv[1]; sys.path.insert(0,S)
sys.argv=[sys.argv[0],S]
import partial as P
import concurrent.futures as cf
fr={}
def f(k):
    if k not in fr:
        _,b=P.get(k); fr[k]=P.black(b) if b else None
    return fr[k]
lines=[]
for lat in (40,45):
    for d in (-1,1): lines.append([(x,int(P.row(lat))+d) for x in range(int(P.col(5)),int(P.col(30)))])
for lon in (5,10,15,20,25,30):
    for d in (-1,1): lines.append([(int(P.col(lon))+d,y) for y in range(int(P.row(58.8)),int(P.row(40.2)))])
def ends(line):
    out=[]; step=24; idx=list(range(0,len(line),step))+[len(line)-1]
    for a,b in zip(idx,idx[1:]):
        fa,fb=f(line[a]),f(line[b])
        if (fa==1)!=(fb==1):
            while b-a>1:
                m=(a+b)//2
                if (f(line[m])==1)==(fa==1): a=m
                else: b=m
            for i in range(max(0,a-2),min(len(line),b+3)): f(line[i]); out.append(line[i])
    return out
with cf.ThreadPoolExecutor(12) as ex: near=[k for r in ex.map(ends,lines) for k in r]
near=sorted(set(near)); part=[k for k in fr if fr[k] not in (None,0,1)]
print("tiles read",len(fr),"at the ends of black runs",len(near),"partly black",len(part))
for k in sorted(part,key=lambda k:-fr[k]): print("part %d-%d %.4f"%(*k,fr[k]))
