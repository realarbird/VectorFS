import re,sys
def load(p):
    b=open(p,'rb').read(); m=re.match(rb'P5\s+(\d+)\s+(\d+)\s+(\d+)\s',b); return int(m[1]),int(m[2]),b[m.end():]
W,H,d=load(sys.argv[1]); x0,dx,nx,y0,dy,ny=map(float,sys.argv[2:8])  # first guesses: pixel of V/nD=0, step per 0.1; pixel of CT=0, step per 0.01
nx=int(nx);ny=int(ny)
px=lambda x,y:255-d[int(y)*W+int(x)]
def centre(f,a,b):
    v=[(q,f(q)) for q in range(int(a),int(b)+1)]; lo=sorted(t for _,t in v)[len(v)//2]; w=[(q,max(0,t-lo)) for q,t in v]; s=sum(t for _,t in w)
    return sum(q*t for q,t in w)/s if s else None
# vertical lines, by strips
def vline(k,ya,yb):
    g=x0+dx*k; return centre(lambda q:sum(px(q,y) for y in range(int(ya),int(yb),3)),g-14,g+14)
def hline(j,xa,xb):
    g=y0-dy*j; return centre(lambda q:sum(px(x,q) for x in range(int(xa),int(xb),2)),g-14,g+14)
for k in range(nx+1):
    xs=[vline(k,y0-dy*(j+1)+20,y0-dy*j-20) for j in range(ny)]; xs=sorted(x for x in xs if x); xk=xs[len(xs)//2]
    out=[]
    for side in(-1,1):
        x=xk+side*9
        if x<2: continue
        hs=[]
        for j in range(ny+1):
            a=(xk-dx+20,xk-20) if k else (xk+20,xk+dx-20); b=(xk+20,xk+dx-20)
            c=[hline(j,*r) for r in ((a,b) if k else (b,))]; c=[q for q in c if q]; hs.append(sum(c)/len(c))
        prof=[sum(px(x+t,y) for t in(-1,0,1))/3 for y in range(H)]
        runs=[];y=0
        while y<H:
            if prof[y]>110:
                a=y
                while y<H and prof[y]>110:y+=1
                w=[max(0,prof[q]-60) for q in range(a,y)]; c=sum(q*t for q,t in zip(range(a,y),w))/sum(w); runs.append((c,y-a,max(prof[a:y])))
            else:y+=1
        for c,n,m in runs:
            j=max((i for i in range(ny+1) if hs[i]>=c),default=None)
            if j is None or j>=ny: continue
            v=(j+(hs[j]-c)/(hs[j]-hs[j+1]))*0.01
            grid=min(abs(hs[i]-c) for i in(j,j+1))
            out.append((round(v,5),n,int(m),'grid' if grid<5 and n<9 else ''))
        out.append('|')
    print("V/nD %.1f x=%.1f"%(k/10,xk),*[o if o=='|' else "%.4f(%d,%d%s)"%(o[0],o[1],o[2],o[3]) for o in out])
