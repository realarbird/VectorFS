"""Zoom 14 tiles on both sides of the European lines, and one further out: how much of each has no ground."""
import math,sys,subprocess,os,zlib,struct,collections,concurrent.futures as cf
S=sys.argv[1]; N=1<<14
col=lambda lon:(lon+180)/360*N
row=lambda lat:(0.5-math.asinh(math.tan(math.radians(lat)))/(2*math.pi))*N
want={}
for lat in (40,45):
    for x in range(int(col(5)),int(col(30)),40):
        for d in (-2,-1,0,1,2): want.setdefault((x,int(row(lat))+d),("p%d"%lat,d))
for lon in (5,10,15,20,25,30):
    for y in range(int(row(58.8)),int(row(40.2)),45):
        for d in (-2,-1,0,1,2): want.setdefault((int(col(lon))+d,y),("m%d"%lon,d))
def get(k):
    p=f"{S}/elev/14-{k[0]}-{k[1]}.png"
    if not os.path.exists(p):
        r=subprocess.run(["curl","-sS","--fail","-m","60","--retry","4","-o",p+".part","https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%d/%d.png"%k],capture_output=True)
        if r.returncode: return k,None
        os.rename(p+".part",p)
    return k,open(p,"rb").read()
def rgb(b):
    assert b[:8]==b"\x89PNG\r\n\x1a\n"; i=8; d=b""; 
    while i<len(b):
        n,t=struct.unpack(">I4s",b[i:i+8]); c=b[i+8:i+8+n]; i+=12+n
        if t==b"IHDR": w,h,bd,ct,_,_,il=struct.unpack(">IIBBBBB",c)
        elif t==b"IDAT": d+=c
        elif t==b"PLTE": pal=c
    raw=zlib.decompress(d); bpp={0:1,2:3,3:1,6:4}[ct]; assert il==0
    if ct in(0,3) and bd<8: return None
    st=w*bpp*bd//8; bpp=bpp*bd//8; out=[]; prev=bytearray(st); p=0
    for _ in range(h):
        f=raw[p]; l=bytearray(raw[p+1:p+1+st]); p+=1+st
        for j in range(st):
            a=l[j-bpp] if j>=bpp else 0; u=prev[j]; c=prev[j-bpp] if j>=bpp else 0
            if f==1:l[j]=(l[j]+a)&255
            elif f==2:l[j]=(l[j]+u)&255
            elif f==3:l[j]=(l[j]+(a+u)//2)&255
            elif f==4:
                q=a+u-c;pa,pb,pc=abs(q-a),abs(q-u),abs(q-c); l[j]=(l[j]+(a if pa<=pb and pa<=pc else u if pb<=pc else c))&255
        out.append(l); prev=l
    return out,bpp
def black(b):
    if len(b)==270: return 1.0
    r=rgb(b)
    if r is None: return None
    o,bpp=r; n=0
    for l in o:
        for j in range(0,len(l),bpp):
            h=l[j]*256+l[j+1]-32768
            n+= h<-11500 or h>9000
    return n/65536
if __name__=="__main__":
    with cf.ThreadPoolExecutor(16) as ex: got=dict(ex.map(get,sorted(want)))
    print(len(got),"asked",sum(v is None for v in got.values()),"failed")
    with cf.ProcessPoolExecutor(3) as ex: fr=dict(zip(got,ex.map(black,[v or b"" for v in got.values()],chunksize=32))) if all(got.values()) else {k:black(v) for k,v in got.items() if v}
    c=collections.Counter()
    for k,f in fr.items():
        kind="?" if f is None else "all" if f==1 else "none" if f==0 else "over half" if f>.5 else "over 5%" if f>.05 else "some"
        c[want[k],kind]+=1
        if f not in (None,0,1): print("partly",k,want[k],round(f,4))
    for w in sorted(set(want.values())): print(w,{k:c[w,k] for k in("all","over half","over 5%","some","none","?") if c[w,k]})
