"""What docs/design/m8-cloud-drawing.md measured before anything was drawn: the clouds' noise and density as cloud_noise.rs and
clouds.wgsl have them, and what thin layers, two layers and coarser marches do to them. Needs numpy.

    python3 -I scripts/clouds/drawing.py depth | steps | shadow
"""
import sys
import numpy as np
def build():
    s=7193; N=3*(5**3+11**3+23**3)+64**3; r=np.empty(N,np.float32)
    for i in range(N):
        s=(s*1664525+1013904223)&0xffffffff; r[i]=s/4294967296.
    k=0; oc=[]
    for c in (5,11,23): oc.append(r[k:k+3*c**3].reshape(c,c,c,3)); k+=3*c**3
    lat=r[k:].reshape(64,64,64); g=np.arange(64)/64.
    z,y,x=np.meshgrid(g,g,g,indexing='ij')
    def wor(P):
        n=P.shape[0]; f=[x*n,y*n,z*n]; i=[np.floor(a).astype(int) for a in f]; best=np.full(x.shape,9.)
        for dz in(-1,0,1):
            for dy in(-1,0,1):
                for dx in(-1,0,1):
                    p=P[(i[2]+dz)%n,(i[1]+dy)%n,(i[0]+dx)%n]
                    best=np.minimum(best,(i[0]+dx+p[...,0]-f[0])**2+(i[1]+dy+p[...,1]-f[1])**2+(i[2]+dz+p[...,2]-f[2])**2)
        return 1-np.minimum(np.sqrt(best),1)
    def val(p):
        f=[x*p,y*p,z*p]; i=[np.floor(a).astype(int) for a in f]; t=[(a-b)**2*(3-2*(a-b)) for a,b in zip(f,i)]
        at=lambda dx,dy,dz:lat[(i[2]+dz)%p,(i[1]+dy)%p,(i[0]+dx)%p]
        e=lambda dy,dz:at(0,dy,dz)+(at(1,dy,dz)-at(0,dy,dz))*t[0]; h=lambda dz:e(0,dz)+(e(1,dz)-e(0,dz))*t[1]
        return h(0)+(h(1)-h(0))*t[2]
    a,b,c=[wor(o) for o in oc]; cells=a*.62+b*.28+c*.1; soft=val(4)*.55+val(8)*.28+val(16)*.17
    return np.stack([np.round(np.clip((soft-(1-cells)*.55)/.62,0,1)*255)/255,np.round((b*.6+c*.4)*255)/255],-1).astype(np.float32)
V=build()
def look(p):   # trilinear, repeating, texel centres at the halves; p in periods, xyz last
    q=(p%1.)*64-.5; i=np.floor(q).astype(int); f=(q-i).astype(np.float32); o=0
    for dz in(0,1):
        for dy in(0,1):
            for dx in(0,1):
                w=(f[...,0] if dx else 1-f[...,0])*(f[...,1] if dy else 1-f[...,1])*(f[...,2] if dz else 1-f[...,2])
                o=o+V[(i[...,2]+dz)%64,(i[...,1]+dy)%64,(i[...,0]+dx)%64]*w[...,None]
    return o
ss=lambda a,b,x:(lambda t:t*t*(3-2*t))(np.clip((x-a)/(b-a),0,1))
def density(p,h,base,top,cover,detailed=True,off=(0,0,0)):   # p world metres (the layer level, z up), h its height
    fr=np.clip((h-base)/(top-base),0,1); prof=ss(0,.1,fr)*(1-ss(.45,1,fr)); o=np.array(off)
    am=np.clip(cover*1.3+(look((p+o)/46000.)[...,0]-.5)*.8,0,1); s=look((p+o)/5200.); m=s[...,0]*.72+s[...,1]*.28
    with np.errstate(divide='ignore',invalid='ignore'): b=np.where(am>0,np.clip((m-(1-am))/np.maximum(am,1e-6),0,1),0)*prof
    if not detailed: return b
    f=look((p+o)/610.); return np.where(b>0,np.clip(b-(1-f[...,1]*.6-f[...,0]*.4)*.34*(1-b),0,1),0)


def depth_and_gaps():
    rng=np.random.default_rng(1); n=6000; xy=rng.uniform(0,460000,(n,2)); hs=rng.uniform(0,46000,n)*0
    def column(base,depth,cover,k,det,off=(0,0,0),m=64):
        z=base+(np.arange(m)+.5)/m*depth; p=np.empty((n,m,3)); p[...,0]=xy[:,None,0];p[...,1]=xy[:,None,1];p[...,2]=z
        return density(p,z[None],base,base+depth,cover,det,off).sum(1)*depth/m*k
    print('Straight up through one layer. seen = share of the sky over half hidden; sun = light through, as the shadow map has it')
    print('depth  k   '+'  '.join(f'cover {c:4}: seen  hid  sun' for c in (.2,.4,.75,1)))
    for depth in (1500,1000,600,300,150):
        for k in sorted({1.,min(1500/depth,5)}):
            r=[]
            for c in (.2,.4,.75,1.):
                o=1-np.exp(-.014*column(1000,depth,c,k,True)); s=np.exp(-.012*column(1000,depth,c,k,False)).mean(); r.append(f'            {(o>.5).mean():.2f} {o.mean():.2f} {s:.2f}')
            print(f'{depth:5} {k:4.1f} '+'  '.join(r))
    print('Two layers at half their own cover, 2,000 m between bases: how the gaps line up')
    for off in ((0,0,0),(23000,23000,23000),(17300,31100,9700)):
        for c in (.5,):
            a=1-np.exp(-.014*column(1000,1500,c,1,True)); b=1-np.exp(-.014*column(3000,1500,c,1,True,off)); print(off,'hidden',a.mean().round(3),b.mean().round(3),'both see through',((1-a)*(1-b)).mean().round(3),'if apart',((1-a).mean()*(1-b).mean()).round(3),'correlation',np.corrcoef(a,b)[0,1].round(2))


def march_steps():
    rng=np.random.default_rng(2); R=6371000.; n=700; az=rng.uniform(0,2*np.pi,n); org=rng.uniform(0,460000,(n,2))
    def cross(a,mu): return R*(-mu+np.sqrt(mu*mu+2*a/R))   # from the ground up to height a
    def alpha(base,depth,cover,e,steps,dith,k):
        mu=np.sin(np.radians(e)); s,f=cross(base,mu),cross(base+depth,mu); f=min(f,s+42000.); st=(f-s)/steps; t=s+st*(np.arange(steps)+dith[:,None])
        h=t*mu+t*t/(2*R); p=np.empty(t.shape+(3,)); c=np.cos(np.radians(e)); p[...,0]=org[:,None,0]+t*c*np.cos(az)[:,None]; p[...,1]=org[:,None,1]+t*c*np.sin(az)[:,None]; p[...,2]=h
        return 1-np.exp(-.014*k*st*density(p,h,base,base+depth,cover).sum(1)),st
    print('Scattered cloud (0.4) seen from the ground: how far one frame is from the full answer (rms of opacity), and the step in metres')
    for base,depth in ((1000,1500),(3000,1500),(1000,600),(3000,600)):
        k=min(1500/depth,5)
        for e in (2,5,15,60):
            ref=np.mean([alpha(base,depth,.4,e,600,np.full(n,d),k)[0] for d in (.25,.75)],0); r=[]
            for m in (48,32,24,16,10):
                a,st=alpha(base,depth,.4,e,m,rng.random(n),k); r.append(f'{m}: {np.sqrt(((a-ref)**2).mean()):.3f} ({st:4.0f} m)')
            print(f'base {base} depth {depth} up {e:2}°  '+'   '.join(r))


def shadow_steps():
    rng=np.random.default_rng(3); n=5000; xy=rng.uniform(0,460000,(n,2))
    def through(base,depth,cover,k,rise,m):
        z=(np.arange(m)+.5)/m*depth; p=np.empty((n,m,3)); run=np.sqrt(1-rise*rise)/rise; p[...,0]=xy[:,None,0]+z*run;p[...,1]=xy[:,None,1];p[...,2]=base+z
        return np.exp(-.012*k*density(p,base+z[None],base,base+depth,cover,False).sum(1)*depth/m/rise)
    print('light through a layer, straight sums of fewer steps against 64: mean, and rms of the difference')
    for depth in (1500,600):
        for sun in (60,20,8):
            for c in (.4,.75):
                r=np.sin(np.radians(sun)); k=min(1500/depth,5); ref=through(2000,depth,c,k,r,64)
                print(f'depth {depth} sun {sun:2}° cover {c}: mean {ref.mean():.3f}  '+'  '.join(f'{m} steps {through(2000,depth,c,k,r,m).mean():.3f} rms {np.sqrt(((through(2000,depth,c,k,r,m)-ref)**2).mean()):.3f}' for m in (16,8,6)))
    fit=lambda c:1-ss(0,.85,np.array(c)); covers=(.1,.2,.3,.4,.5,.6,.75,.9,1)
    for sun in (60,40,20,8,3):   # haze_light.wgsl's average_light: the fit to the power sqrt(0.87 / rise)
        r=max(np.sin(np.radians(sun)),.05); print(f'sun {sun:2}°: average_light is off by at most',max(abs(float(through(2000,1500,c,1,r,16).mean()-fit(c)**np.sqrt(.87/r))) for c in covers).__round__(3))
    print('mean light for covers', [(c,round(float(through(2000,1500,c,1,np.sin(1.05),16).mean()),2),round(float(fit(c)),2)) for c in (.1,.2,.3,.4,.5,.6,.75,.9,1)])


{'depth': depth_and_gaps, 'steps': march_steps, 'shadow': shadow_steps}[sys.argv[1]]()
