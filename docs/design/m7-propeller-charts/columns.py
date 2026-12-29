import re,sys
b=open(sys.argv[1],'rb').read(); m=re.match(rb'P5\s+(\d+)\s+(\d+)\s+(\d+)\s',b); W,H,d=int(m[1]),int(m[2]),b[m.end():]
px=lambda x,y:255-d[y*W+x]
def runs(p,t,lo=60):
    out=[];y=0
    while y<len(p):
        if p[y]>t:
            a=y
            while y<len(p) and p[y]>t:y+=1
            w=[max(0,p[q]-lo) for q in range(a,y)]; out.append((round(sum(q*k for q,k in zip(range(a,y),w))/sum(w),1),y-a,int(max(p[a:y]))))
        else:y+=1
    return out
for X in map(int,sys.argv[2:]):
    print(X,runs([sum(px(X+t,y) for t in(-1,0,1))/3 for y in range(H)],100))
Y=int(H*.955)
for y in (int(H*.9),int(H*.5),int(H*.12)): print('row',y,[r[:2] for r in runs([sum(px(x,y+t) for t in(-1,0,1))/3 for x in range(W)],90)])
