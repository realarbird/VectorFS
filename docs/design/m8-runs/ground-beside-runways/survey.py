# How flat is the ground beside runways in the elevation tiles the app uses? ICAO Annex 14 grades a strip 75 m each side
# of the centerline of a long runway: under 2.5% across and about 1.5 to 2% along. So ground there steeper than 5% over
# 30 m isn't real, but for a few runways on a mountainside.
import sys,os,io,hashlib,urllib.request,concurrent.futures as cf
import numpy as np
from PIL import Image
from math import *
S,N=sys.argv[1],int(sys.argv[2]); Z=14; C=S+'/tiles'; os.makedirs(C,exist_ok=True)
R=[l.strip().split(',')[1:] for l in open(S+'/runways.txt') if l.startswith('THROW')]
A={}
for r in R:
    if float(r[6])>=1800 and float(r[7])>=30: A.setdefault(r[0],[]).append(r)
pick=sorted(A,key=lambda c:hashlib.sha256(c.encode()).hexdigest())[:N]
for c in ('RJTT','KBOS','KLAX','KSFO','EGLL','KJFK'):
    if c not in pick: pick.append(c)
def px(la,lo):
    n=256*2**Z; return (lo+180)/360*n,(1-asinh(tan(radians(la)))/pi)/2*n
def get(k):
    f=f'{C}/{k[0]}-{k[1]}.npy'
    if not os.path.exists(f):
        for t in range(4):
            try: b=urllib.request.urlopen(f'https://elevation-tiles-prod.s3.amazonaws.com/terrarium/{Z}/{k[0]}/{k[1]}.png',timeout=30).read(); break
            except Exception as e:
                if t==3: return None
        a=np.asarray(Image.open(io.BytesIO(b)).convert('RGB')).astype(np.float32); np.save(f,a[...,0]*256+a[...,1]+a[...,2]/256-32768)
    return np.load(f)
def points(r):
    la,lo,ea,eo=(float(v) for v in r[2:6]); m=111320.; k=m*cos(radians(la)); dx,dy=(eo-lo)*k,(ea-la)*m; L=hypot(dx,dy); ux,uy=dx/L,dy/L
    s=np.arange(0,L+1,30.); t=np.arange(-300,301,15.); X=s[:,None]*ux+t[None]*uy; Y=s[:,None]*uy-t[None]*ux
    return s,t,la+Y/m,lo+X/k
out=[]
def one(c):
    best=max(A.get(c) or [r for r in R if r[0]==c],key=lambda r:float(r[6])); s,t,la,lo=points(best); n=256*2**Z
    x=(lo+180)/360*n-.5; y=(1-np.arcsinh(np.tan(np.radians(la)))/pi)/2*n-.5
    ks={(int(a)//256,int(b)//256) for a,b in zip(np.concatenate([x.ravel(),x.ravel()+1]),np.concatenate([y.ravel(),y.ravel()+1]))}|{(int(a+1)//256,int(b)//256) for a,b in zip(x.ravel(),y.ravel())}|{(int(a)//256,int(b+1)//256) for a,b in zip(x.ravel(),y.ravel())}
    T={k:get(k) for k in ks}
    if any(v is None for v in T.values()): return c,None
    xi,yi=np.floor(x).astype(int),np.floor(y).astype(int); fx,fy=x-xi,y-yi
    at=np.vectorize(lambda a,b:T[(a//256,b//256)][b%256,a%256])
    h=(at(xi,yi)*(1-fx)+at(xi+1,yi)*fx)*(1-fy)+(at(xi,yi+1)*(1-fx)+at(xi+1,yi+1)*fx)*fy
    al=np.abs(h[1:]-h[:-1])/30; ac=np.abs(h[:,2:]-h[:,:-2])/30; g=np.maximum(al[:,1:-1],ac[:-1]); ti=t[1:-1]
    strip=np.abs(ti)<=75; field=np.abs(ti)<=285
    mid=np.abs(t)<=22; p=np.polyfit(s/s[-1],h[:,mid].mean(1),4); off=h-np.polyval(p,s/s[-1])[:,None]; near=np.abs(t)<=75
    return c,(best[1],float(best[6]),100*(g[:,strip]>.05).mean(),100*(g[:,field]>.05).mean(),np.percentile(np.abs(off[:,near]),95),np.abs(off[:,near]).max(),100*g[:,strip].max(),float(np.median(h[:,mid])))
with cf.ThreadPoolExecutor(4) as ex: out=list(ex.map(one,pick))
print('airport,runway,m,strip over 5% (share %),within 285 m,95th off the runway line in the strip m,most m,steepest %,height m')
for c,v in out: print(c,'no tiles' if v is None else ','.join(str(round(q,1)) if not isinstance(q,str) else q for q in v),sep=',')
V=np.array([v[2:] for c,v in out[:N] if v]); print('#',len(V),'airports of',N)
for i,n in enumerate(['strip over 5%','within 285 m','95th off','most off','steepest']): print('#',n,'tenths',np.round(np.percentile(V[:,i],range(10,100,10)),1))
for q in (1,5,10,20): print(f'# airports with over {q}% of the strip steeper than 5%: {(V[:,0]>q).mean()*100:.0f}%')
