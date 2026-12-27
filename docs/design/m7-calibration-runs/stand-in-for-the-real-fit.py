# A point-mass stand-in for the strips, to predict the real air fit from. The propeller's and engine's equations are
# aerodynamics.rs's own; the airframe is one parabola in three shares (wing, tail and fin, body), set to run 22's rows.
import re, numpy as np
from math import *
G=9.80665; W=1157.0; S=16.17; D=1.93; KT=.514444; FT=.3048
def air(ft,dT):
    h=ft*FT; T0=288.15-.0065*h; p=101325*(T0/288.15)**5.25588; T=T0+dT; return p,T,p/(287.053*T)
def ss(a,b,x): t=min(1,max(0,(x-a)/(b-a))); return t*t*(3-2*t)
def prop(rpm,V,rho,kt,kp):
    n=max(rpm,0)/60; adv=V/(max(n,3)*D); j=min(adv,1.25); past=max(0,adv-1.25)
    f=lambda x:.06-.022183073826246576*x+.058567973629838316*x*x-.07998938158019016*x**3
    sl=-.022183073826246576+2*.058567973629838316*1.25-3*.07998938158019016*1.5625
    cp=min(.075,max(-.05,f(j)+sl*past)); ct=min(.09,max(-.09,.065+.005*ss(0,.4,j)+.073*j-.143*j*j+(.073-.3575)*past))-.04*ss(.85,1.1,adv)
    return ct*rho*n*n*D**4*kt, cp/(2*pi)*rho*n*n*D**5*kp
def torque(rpm,p,T,ind,pump):
    r=rpm/2700; sh=min(1.02,max(.1,(1-.32*(r-.8)**2)/.9872)); ch=p/101325*(288.15/T)**ind; pd=max(0,1-p/101325); rd=max(0,1-r)
    return 134226/(2700*pi/30)*sh*max(0,ch-pump*pd)*max(0,1-70*pd**3*rd**2)
def bis(f,a,b):
    fa=f(a)
    for _ in range(60):
        m=(a+b)/2; fm=f(m)
        if (fm>0)==(fa>0): a,fa=m,fm
        else: b=m
    return (a+b)/2
CAL=dict(w=.105,t=.035,k=.055,b=1.0)
def drag(V,rho,x):
    q=.5*rho*V*V; cl=W*G/(q*S); return q*(CAL['w']*x[0]+CAL['t']*x[1]+CAL['b']*x[2]+S*CAL['k']*cl*cl)
fric=lambda r:2*tanh(r/80)
def full(V,p,T,rho,x): return bis(lambda r:torque(r,p,T,x[7],x[8])-prop(r,V,rho,1,x[6])[1]-fric(r),900,3400)
def gph(tq,rpm): return (max(0,tq*rpm*pi/30)*6.45e-8+.00122)/(6*.45359237/3600)
def rows(x,R):
    out=[]
    for kind,o,a in R:
        if kind=='fpm':
            ft,kias,dT=a; p,T,rho=air(ft,dT); V=kias*KT*sqrt(1.225/rho); r=full(V,p,T,rho,x); th=prop(r,V,rho,x[5],x[6])[0]
            p2,T2,rho2=air(ft+100,dT); dV=(kias*KT*sqrt(1.225/rho2)-V)/(100*FT); out.append((th-drag(V,rho,x))*V/(W*G)/(1+V/G*dV)/(FT/60))
        elif kind=='srpm': p,T,rho=air(0,0); out.append(full(0,p,T,rho,x))
        elif kind=='vmax':
            ft,dT=a; p,T,rho=air(ft,dT); V=bis(lambda v:prop(full(v,p,T,rho,x),v,rho,x[5],x[6])[0]-drag(v,rho,x),45,100); r=full(V,p,T,rho,x); out+= [V/KT,gph(torque(r,p,T,x[7],x[8]),r)]
        elif kind=='cruise':
            ft,dT,kt=a; p,T,rho=air(ft,dT); V=kt*KT; r=bis(lambda r:prop(r,V,rho,x[5],x[6])[0]-drag(V,rho,x),1200,3400); tq=prop(r,V,rho,x[5],x[6])[1]+fric(r); out+=[r,gph(tq,r)]
        elif kind=='glide':
            # From 12,000 ft down: windmilling, and the friction is the engine's own small one; averaged over the height.
            hs=[]
            for ft in range(500,12000,1000):
                p,T,rho=air(ft,0); V=68*KT*sqrt(1.225/rho); r=bis(lambda r:-prop(r,V,rho,1,x[6])[1]-fric(r),100,3400) if CAL.get('wm') else 0
                th=prop(r,V,rho,x[5],x[6])[0] if r else 0; hs.append((drag(V,rho,x)-th)/(W*G))
            out.append(1/np.mean(hs)) if True else 0
    return np.array(out)
isa=lambda ft,oat: oat-(15-.0019812*ft)
R=[('fpm',[730],(0,74,0)),('fpm',[405],(8000,72,0)),('srpm',[2350],()),('vmax',[124,10.4],(8000,0)),('cruise',[2500,8.6],(8000,0,112)),('glide',[18*1852/3657.6],())]
R+=[('fpm',[o],(ft,k,isa(ft,t))) for ft,k,t,o in [(0,74,-20,855),(0,74,40,645),(2000,73,20,625),(4000,73,0,620),(6000,73,20,450),(10000,72,0,300),(12000,72,-20,255)]]
for ft,r,d,k,g in [(2000,2550,0,118,10.5),(4000,2500,0,115,9.5),(4000,2300,0,102,7.7),(6000,2500,0,114,9),(6000,2300,0,101,7.4),(8000,2700,-20,125,11.1),(8000,2700,20,123,9.7),(10000,2700,0,123,9.8),(10000,2500,0,111,8.2),(12000,2650,0,119,8.9),(12000,2500,0,109,7.8)]:
    R.append(('vmax',[k,g],(ft,d)) if r==2700 else ('cruise',[r,g],(ft,d,k)))
obs=np.array([o for _,os,_ in R for o in os],float); kinds=[(k,i) for k,os,_ in R for i in range(len(os))]
def u(k,i,o): return .1*o if k=='fpm' or i==1 else 50 if k=='srpm' else 1. if k=='vmax' else 75. if k=='cruise' else .15*o
U=np.array([u(k,i,o) for (k,i),o in zip(kinds,obs)])
def res(x):
    r=(rows(x,R)-obs)/U; i=kinds.index(('srpm',0)); r[i]=np.sign(r[i])*max(0,abs(r[i])-1); return r
x0=np.array([1,1,.19,1,1,1,1,.94,.1]); lo=np.array([.8,.8,.1,.85,.7,.8,.8,.7,0]); hi=np.array([2.5,2.5,.6,1.15,1.3,1.2,1.2,1.2,.2]); sg=np.array([.5,.5,.15,.08,.15,.1,.1,.15,.05])
SV0=np.array([.7746,1.5129,1.7951]); SA4=np.array([-8.56,-8.3,-8.0]); SA5=np.array([0,-.36,-.72])
def allr(x,w=1.): return np.concatenate([SV0+SA4*(x[3]-1)+SA5*(x[4]-1),res(x),w*(x-x0)/sg])
def lm(x,f):
    lam=1e-3; r=f(x); phi=r@r
    for it in range(60):
        J=np.stack([(f(x+e)-f(x-e))/(2*e.sum()) for e in np.diag(1e-3*(hi-lo))],1); A=J.T@J; g=J.T@r
        free=~(((x<=lo)&(g>0))|((x>=hi)&(g<0)))
        while True:
            H=A[np.ix_(free,free)]; d=np.zeros(9); d[free]=np.linalg.solve(H+lam*np.diag(np.diag(H)),-g[free]); xn=np.clip(x+d,lo,hi); rn=f(xn); pn=rn@rn
            if pn<phi: break
            lam*=10
            if lam>1e12: return x,phi,it
        done=(phi-pn)/phi<1e-9; x,r,phi=xn,rn,pn; lam/=10
        if done: return x,phi,it
    return x,phi,it


t=[l for l in open('docs/design/m7-calibration-runs/22-rows-revision.txt') if l.count('|')==3 and 'KCAS' not in l]
run=np.array([float(l.split('|')[2]) for l in t]); s=(.320-.19)/.14; CAL.update(w=.105*s,t=.035*s,k=.0475)
gi=kinds.index(('glide',0)); base=rows(x0,R); ratio=run/base; gl=1/run[gi]-1/base[gi]
def model(x):
    m=rows(x,R); g=1/(1/m[gi]+gl*x[5]); m=m*ratio; m[gi]=g; return m
def resid(m):
    r=(m-obs)/U; i=kinds.index(('srpm',0)); r[i]=np.sign(r[i])*max(0,abs(r[i])-1); return r
def f(x,w=1.): return np.concatenate([SV0+SA4*(x[3]-1)+SA5*(x[4]-1),resid(model(x)),w*(x-x0)/sg])
N='A1 A2 A3 A4 A5 A6 A7 A8 A9'.split()
def show(name,x,phi,it):
    r=f(x); print(name,'| phi %.1f data %.1f prior %.1f trials %d |'%(phi,(r[:-9]**2).sum(),(r[-9:]**2).sum(),it),' '.join(f'{n} {v:.3f}{"*" if v<=l or v>=h else ""}' for n,v,l,h in zip(N,x,lo,hi)))
r0=f(x0); print('at the estimates: phi %.0f'%(r0@r0))
x,phi,it=lm(x0,f); show('the fit',x,phi,it); m=model(x); r=resid(m)
print('stalls',np.round(f(x)[:3],2))
for (k,i),o,a,q in zip(kinds,obs,m,r): print('%-6s %d %7.1f -> %7.1f  %+.2f u'%(k,i,o,a,q))
for nm,sel in [('without the fuel flows',lambda k,i:not(i==1)),('without the cruise RPM',lambda k,i:k!='cruise' or i==1),('without the climbs',lambda k,i:k!='fpm')]:
    mask=np.array([sel(k,i) for k,i in kinds]); h=lambda x:np.concatenate([f(x)[:3],resid(model(x))*mask,f(x)[-9:]]); y,p,n=lm(x0,h); show(nm,y,p,n)
