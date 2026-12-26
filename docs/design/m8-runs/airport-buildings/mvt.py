import sys,json,math,gzip
def varint(b,i):
    r=s=0
    while True:
        c=b[i]; i+=1; r|=(c&127)<<s; s+=7
        if c<128: return r,i
def fields(b):
    i=0
    while i<len(b):
        k,i=varint(b,i); f,w=k>>3,k&7
        if w==0: v,i=varint(b,i)
        elif w==2:
            n,i=varint(b,i); v=b[i:i+n]; i+=n
        elif w==5: v=b[i:i+4]; i+=4
        elif w==1: v=b[i:i+8]; i+=8
        else: raise ValueError(w)
        yield f,w,v
import struct
def value(b):
    for f,w,v in fields(b):
        if f==1: return v.decode('utf8','replace')
        if f==2: return struct.unpack('<f',v)[0]
        if f==3: return struct.unpack('<d',v)[0]
        if f in(4,5): return v
        if f==6: return (v>>1)^-(v&1)
        if f==7: return bool(v)
def packed(b):
    i=0; o=[]
    while i<len(b): v,i=varint(b,i); o.append(v)
    return o
def layers(b):
    for f,w,v in fields(b):
        if f!=3: continue
        name=None; keys=[]; vals=[]; feats=[]; ext=4096
        for g,_,x in fields(v):
            if g==1: name=x.decode()
            elif g==2: feats.append(x)
            elif g==3: keys.append(x.decode())
            elif g==4: vals.append(value(x))
            elif g==5: ext=x
        out=[]
        for x in feats:
            tags={}; geom=[]; typ=0; fid=0
            for g,_,y in fields(x):
                if g==1: fid=y
                elif g==2:
                    t=packed(y); tags={keys[t[i]]:vals[t[i+1]] for i in range(0,len(t),2)}
                elif g==3: typ=y
                elif g==4: geom=packed(y)
            rings=[]; cx=cy=0; i=0; cur=[]
            while i<len(geom):
                c=geom[i]; i+=1; op,n=c&7,c>>3
                if op==7:
                    rings.append(cur); cur=[]; continue
                for _ in range(n):
                    dx,dy=geom[i],geom[i+1]; i+=2
                    cx+=(dx>>1)^-(dx&1); cy+=(dy>>1)^-(dy&1)
                    if op==1 and cur: rings.append(cur); cur=[]
                    cur.append((cx/ext,cy/ext))
            if cur: rings.append(cur)
            out.append((fid,typ,tags,rings))
        yield name,out
def ll(z,x,y,p):
    n=2**z; X=(x+p[0])/n; Y=(y+p[1])/n
    return math.degrees(math.atan(math.sinh(math.pi*(1-2*Y)))),X*360-180
def tile(z,lat,lon):
    n=2**z; r=math.radians(lat)
    return int((lon+180)/360*n),int((1-math.asinh(math.tan(r))/math.pi)/2*n)
def load(path):
    b=open(path,'rb').read()
    return gzip.decompress(b) if b[:2]==b'\x1f\x8b' else b
