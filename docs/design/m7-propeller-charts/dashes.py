import re,sys
b=open('g8-09.pgm','rb').read(); m=re.match(rb'P5\s+(\d+)\s+(\d+)\s+(\d+)\s',b); W,H,d=int(m[1]),int(m[2]),b[m.end():]
px=lambda x,y:255-d[y*W+x]
xs=[37.4,184.9,337.0,485.2]
def grid(j,x):
    best=[]
    g=2298-149.8*j
    prof=[(q,sum(px(t,q) for t in range(max(45,x-55),x+55,2))) for q in range(int(g)-14,int(g)+15)]
    lo=sorted(p for _,p in prof)[14]; w=[(q,max(0,p-lo)) for q,p in prof]; return sum(q*p for q,p in w)/sum(p for _,p in w)
for a,b_,lo,hi in ((0.004,0.13,.0925,.0995),(0.15,0.27,.1010,.1048),(0.004,0.16,.1070,.1135),(.004,.13,.1025,.1050)):
    out=[]; v=a
    while v<=b_:
        k=min(2,int(v*10)); x=int(round(xs[k]+(xs[k+1]-xs[k])*(v*10-k)))
        j=int(lo*100); g=[grid(j+i,x) for i in range(3)]
        y1=g[0]-(lo*100-j)*(g[0]-g[1]); y2=int(g[0]-(hi*100-j)*(g[0]-g[1]))
        c=[(q,px(x,q)) for q in range(y2,int(y1)+1)]; dark=[(q,t) for q,t in c if t>150]
        if dark:
            q=sum(q*t for q,t in dark)/sum(t for _,t in dark); val=(j+(g[0]-q)/(g[0]-g[1]))/100
            out.append("%.3f:%.4f/%d"%(v,val,len(dark)))
        v+=.006
    print(lo,hi,' '.join(out)); print()
