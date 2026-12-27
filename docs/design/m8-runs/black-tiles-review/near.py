"""Zoom 14 elevation tiles beside the lines where Europe's survey files meet, near airports, that are partly black.

    python3 -I partial_near.py <airports.tsv: ident, a flag, latitude, longitude, ...> <black-airports.tsv> <work folder> [km]

Reads both tiles on either side of every meridian and parallel that's a multiple of 5 degrees, and the one on it, within
[km] of an airport, and every tile within 5 km of the airports with black ones. A tile is kept only if some of it is black.
"""
import sys,math,os,re,zlib,struct,subprocess,collections,concurrent.futures as cf
air,known,work=sys.argv[1:4]; KM=float(sys.argv[4]) if len(sys.argv)>4 else 15.0
N=1<<14
col=lambda lon:(lon+180)/360*N
row=lambda lat:(0.5-math.asinh(math.tan(math.radians(lat)))/(2*math.pi))*N
lon_of=lambda x:x/N*360-180
lat_of=lambda y:math.degrees(math.atan(math.sinh(math.pi*(1-2*y/N))))
A={}
for l in open(air,encoding="utf8"):
    f=l.rstrip("\n").split("\t")
    try: A[f[0]]=(float(f[2]),float(f[3]))
    except (ValueError,IndexError): pass
black={l.split("\t")[0] for l in open(known)}
want=set()
def box(lat,lon,km):
    k=km/(40075.0*math.cos(math.radians(lat))/N); return col(lon),row(lat),k
for i,(lat,lon) in A.items():
    if i in black:
        c,r,k=box(lat,lon,5)
        want|={(x,y) for x in range(int(c-k),int(c+k)+1) for y in range(int(r-k),int(r+k)+1)}
    if not(27<lat<72 and -32<lon<47): continue
    c,r,k=box(lat,lon,KM)
    for m in range(-30,46,5):
        if abs(col(m)-c)<k+2:
            want|={(int(col(m))+d,y) for d in(-2,-1,0,1) for y in range(int(r-k),int(r+k)+1)}
    for p in range(30,71,5):
        if abs(row(p)-r)<k+2:
            want|={(x,int(row(p))+d) for d in(-1,0,1) for x in range(int(c-k),int(c+k)+1)}
want=sorted(want); print("# airports",len(A),"tiles to read",len(want),flush=True)
def unpack(b):
    i=8; d=b""
    while i<len(b):
        n,t=struct.unpack(">I4s",b[i:i+8]); c=b[i+8:i+8+n]; i+=12+n
        if t==b"IHDR": h=struct.unpack(">IIBBBBB",c)
        elif t==b"IDAT": d+=c
    return h,zlib.decompress(d)
def count(b):
    """Posts black, and posts otherwise out of what ground can be."""
    if len(b)==270: return 65536,0
    (w,hh,bd,ct,_,_,il),raw=unpack(b)
    if ct not in(2,6) or bd!=8 or il: return None
    if b"\0"*12 not in raw: return 0,0
    bpp=3 if ct==2 else 4; st=w*bpp; prev=bytearray(st); p=0; n=o=0
    for _ in range(hh):
        f=raw[p]; l=bytearray(raw[p+1:p+1+st]); p+=1+st
        if f==1:
            for j in range(bpp,st): l[j]=(l[j]+l[j-bpp])&255
        elif f==2: l=bytearray((a+u)&255 for a,u in zip(l,prev))
        elif f==3:
            for j in range(st): l[j]=(l[j]+((l[j-bpp] if j>=bpp else 0)+prev[j])//2)&255
        elif f==4:
            for j in range(st):
                a=l[j-bpp] if j>=bpp else 0;u=prev[j];c=prev[j-bpp] if j>=bpp else 0;q=a+u-c;pa,pb,pc=abs(q-a),abs(q-u),abs(q-c)
                l[j]=(l[j]+(a if pa<=pb and pa<=pc else u if pb<=pc else c))&255
        for r,g,bl in zip(l[0::bpp],l[1::bpp],l[2::bpp]):
            if r==0 and g==0 and bl==0: n+=1
            else:
                h=r*256+g-32768; o+= h<-11500 or h>9000
        prev=l
    return n,o
def batch(ks):
    d=f"{work}/b{ks[0][0]}-{ks[0][1]}"; os.makedirs(d,exist_ok=True)
    left=list(ks)
    for turn in range(4):
        with open(d+"/c","w") as f: f.writelines(f'url = "https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/{x}/{y}.png"\noutput = "{d}/{x}-{y}"\n' for x,y in left)
        subprocess.run(["curl","-sS","--fail","--parallel","--parallel-max","8","-m","300","-K",d+"/c"],capture_output=True)
        def ok(k):
            try: b=open(f"{d}/{k[0]}-{k[1]}","rb").read(); return b[:4]==b"\x89PNG" and b[-8:-4]==b"IEND"
            except OSError: return False
        left=[k for k in left if not ok(k)]
        if not left: break
    out=[]
    for x,y in ks:
        p=f"{d}/{x}-{y}"
        if (x,y) in left: out.append(((x,y),"missing")); continue
        r=count(open(p,"rb").read()); out.append(((x,y),r))
        if r is None or 0<r[0]<65536: os.rename(p,f"{work}/14-{x}-{y}.png")
        else: os.remove(p)
    import shutil; shutil.rmtree(d,ignore_errors=True)
    return out
if __name__=="__main__":
    os.makedirs(work,exist_ok=True); R={}
    with cf.ProcessPoolExecutor(4) as ex:
        for i,o in enumerate(ex.map(batch,[want[i:i+100] for i in range(0,len(want),100)])):
            R.update(o)
            if i%20==0: print("#",len(R),flush=True)
    c=collections.Counter("missing" if v=="missing" else "unread" if v is None else "all" if v[0]==65536 else "partly" if v[0] else "none" for v in R.values()); print("#",dict(c))
    def near(k):
        la,lo=lat_of(k[1]+.5),lon_of(k[0]+.5)
        return min((math.hypot((la-a)*111.2,(lo-b)*111.2*math.cos(math.radians(la))),i) for i,(a,b) in A.items())
    for k,v in sorted(R.items(),key=lambda t:-(t[1][0] if isinstance(t[1],tuple) else 0)):
        if isinstance(v,tuple) and 0<v[0]<65536: d,i=near(k); print("PART 14/%d/%d black %d (%.2f%%), other false %d, %.4f %.4f, %s %.1f km"%(*k,v[0],v[0]/655.36,v[1],lat_of(k[1]+.5),lon_of(k[0]+.5),i,d))
        elif not isinstance(v,tuple): print("OTHER",k,v)
