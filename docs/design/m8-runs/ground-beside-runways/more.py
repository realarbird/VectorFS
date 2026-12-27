import sys; sys.argv=['x','/tmp/claude-0/s/087324459038/scratchpad/ground','0']
import numpy as np, contextlib, io
with contextlib.redirect_stdout(io.StringIO()): exec(open('survey.py').read().split('out=[]')[0])
L=[l.strip().split(',') for l in open('survey.txt') if l[0]!='#' and not l.startswith('airport')][:150]
def region(c):
    r=max(A.get(c) or [],key=lambda r:float(r[6])); la,lo=float(r[2]),float(r[3])
    if c[0]=='K' and len(c)==4 and la>24 or c[0]=='P' and la>50: return 'United States'
    if la>=60: return 'north of 60'
    if -170<lo<-30: return 'rest of the Americas'
    if lo<45 and la>35: return 'Europe'
    if lo<55: return 'Africa and Middle East'
    return 'Asia and Pacific'
G={}
for l in L: G.setdefault(region(l[0]),[]).append(float(l[3]))
for k,v in sorted(G.items()): print(f'{k}: {len(v)} airports, over 5% of the strip too steep at {sum(q>5 for q in v)}, over 20% at {sum(q>20 for q in v)}, median {np.median(v):.1f}%')
def heights(c):
    best=max(A[c],key=lambda r:float(r[6])); la,lo,ea,eo=(float(v) for v in best[2:6]); m=111320.; k=m*cos(radians(la)); dx,dy=(eo-lo)*k,(ea-la)*m; D=hypot(dx,dy); ux,uy=dx/D,dy/D
    s=np.arange(-600,D+601,15.); t=np.arange(-900,901,15.); X=s[:,None]*ux+t[None]*uy; Y=s[:,None]*uy-t[None]*ux; la2,lo2=la+Y/m,lo+X/k; n=256*2**Z
    x=(lo2+180)/360*n-.5; y=(1-np.arcsinh(np.tan(np.radians(la2)))/pi)/2*n-.5; xi,yi=np.floor(x).astype(int),np.floor(y).astype(int); fx,fy=x-xi,y-yi
    T={}
    def at(a,b):
        out=np.empty(a.shape); ka,kb=a//256,b//256
        for q in set(zip(ka.ravel(),kb.ravel())):
            if q not in T: T[q]=get((int(q[0]),int(q[1])))
            w=(ka==q[0])&(kb==q[1]); out[w]=T[q][b[w]%256,a[w]%256]
        return out
    return s,t,D,(at(xi,yi)*(1-fx)+at(xi+1,yi)*fx)*(1-fy)+(at(xi,yi+1)*(1-fx)+at(xi+1,yi+1)*fx)*fy
def blur(h,sig):
    r=int(3*sig/15); k=np.exp(-.5*(np.arange(-r,r+1)*15/sig)**2); k/=k.sum()
    for ax in (0,1): h=np.apply_along_axis(lambda v:np.convolve(np.pad(v,r,mode='reflect',reflect_type='odd'),k,'valid'),ax,h)
    return h
def share(s,t,D,h):
    al=np.abs(h[2:]-h[:-2])/30; ac=np.abs(h[:,2:]-h[:,:-2])/30; g=np.maximum(al[:,1:-1],ac[1:-1]); w=(s[1:-1]>=0)&(s[1:-1]<=D); return 100*(g[w][:,np.abs(t[1:-1])<=75]>.05).mean()
bad=[l[0] for l in L if float(l[3])>5]; good=[l[0] for l in L if float(l[3])<=1]
for name,cs in (('bad',bad[:30]),('good',good[:15])):
    tab=[]
    for c in cs:
        s,t,D,h=heights(c); b=[blur(h,q) for q in (50,100,200)]; tab.append([share(s,t,D,h)]+[share(s,t,D,q) for q in b]+[np.percentile(np.abs(b[1]-h)[:,np.abs(t)<=300],95)])
    V=np.array(tab); print(f'{name}, {len(cs)}: share too steep, raw and smoothed over 50, 100 and 200 m, medians',np.round(np.median(V[:,:4],0),1),'worst',np.round(V[:,:4].max(0),1),'| 100 m moves the ground by, 95th, m: median %.1f worst %.1f'%(np.median(V[:,4]),V[:,4].max()))
