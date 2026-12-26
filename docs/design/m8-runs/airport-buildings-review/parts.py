import collections
S='/tmp/claude-0/s/624733534552/scratchpad/run/'
FRESH=('CYYZ','KPHX','LEMD','RKSI','SBGR')
def load(p):
    T={};P={}
    for l in open(S+p):
        f=l.rstrip('\n').split(' ')
        if f[0]=='tile': T[f[1],f[2]]=dict(zip(f[3::2],map(int,f[4::2])))
        else: P[f[1],f[2],int(f[3]),int(f[4])]=(f[5]=='true',int(f[6]),float(f[7]),f[8])
    return T,P
def clip(r,e):
    for ax,at,k in ((0,0,1),(0,e,-1),(1,0,1),(1,e,-1)):
        o=[]
        for a,b in zip(r[-1:]+r[:-1],r):
            ia,ib=(a[ax]-at)*k>=0,(b[ax]-at)*k>=0
            if ia!=ib: t=(at-a[ax])/(b[ax]-a[ax]); o.append((a[0]+t*(b[0]-a[0]),a[1]+t*(b[1]-a[1])))
            if ib: o.append(b)
        r=o
        if not r: return 0.
    return abs(sum(a[0]*b[1]-b[0]*a[1] for a,b in zip(r,r[1:]+r[:1])))/2
def want(s,e):
    R=[[tuple(map(int,q.split(','))) for q in r.split(';')] for r in s.split('|')]
    a=[clip(r,e)*(4096/e)**2 for r in R]; return a[0]-sum(a[1:]),len(R)-1
Tb,Pb=load('parts-before.txt'); Ta,Pa=load('parts-after.txt')
for grp in ('sixteen','fresh'):
    inn=lambda n:(n in FRESH)==(grp=='fresh')
    keys=[k for k in set(Pa)|set(Pb) if inn(k[0])]
    d=lambda P,k:k in P and P[k][2]>=0
    # a holeless drawn part isn't listed; in the other list only if undrawn there
    gained=[k for k in keys if (k in Pb and Pb[k][2]<0) and (k not in Pa or Pa[k][2]>=0)]
    lost=[k for k in keys if (k in Pa and Pa[k][2]<0) and (k not in Pb or Pb[k][2]>=0)]
    print('==',grp,'tiles',sum(inn(k[0]) for k in Ta),'invalid before',sum(v['invalid'] for k,v in Tb.items() if inn(k[0])),'after',sum(v['invalid'] for k,v in Ta.items() if inn(k[0])),'limited',sum(v['limited'] for k,v in Tb.items() if inn(k[0])),'to',sum(v['limited'] for k,v in Ta.items() if inn(k[0])),'gained',len(gained),'lost',len(lost))
    print('  full tiles',[(k,v['triangles'],v['limited'],Tb[k]['limited']) for k,v in Ta.items() if inn(k[0]) and (v['limited'] or Tb[k]['limited'])])
    off=[]
    for k,(h,e,roof,s) in Pa.items():
        if inn(k[0]) and roof>=0:
            w,n=want(s,e)
            if w>50: off.append((abs(roof/w-1),k,round(roof),round(w),n))
    off.sort(reverse=True); print('  courtyard roofs compared',len(off),'worst',off[:4])
    for k in gained:
        if k in Pa: w,n=want(Pa[k][3],Pa[k][1]); print('  gained',*k,'courtyards',n,'roof',round(Pa[k][2]),'of',round(w),'ratio %.5f'%(Pa[k][2]/w if w else 0))
        else: w,n=want(Pb[k][3],Pb[k][1]); print('  gained',*k,'courtyards',n,'(no roof area) map',round(w))
    for k in lost: w,n=want(Pa[k][3],Pa[k][1]); print('  lost',*k,'courtyards',n,'map',round(w),'units, about',round(w*.44*.44),'m2')
    still=[k for k in keys if k in Pa and k in Pb and Pa[k][2]<0 and not Pa[k][0] and Tb[k[:2]]['invalid'] and Ta[k[:2]]['invalid'] and '|' in Pa[k][3] and want(Pa[k][3],Pa[k][1])[0]>4]
    print('  still undrawn with a courtyard, in a tile with a refusal:',still[:8])
print('-----')
import math
def m2(k,w):
    y=int(k[1].split('-')[1]); lat=math.atan(math.sinh(math.pi*(1-2*(y+.5)/16384))); return w*(40075016.686*math.cos(lat)/16384/4096)**2
for grp in ('sixteen','fresh'):
    inn=lambda n:(n in FRESH)==(grp=='fresh'); G=L=0; g=l=0; full=[0,0,0,0]
    for k in set(Pa)|set(Pb):
        if not inn(k[0]): continue
        a=Pa.get(k); b=Pb.get(k); da=a is None or a[2]>=0; db=b is None or b[2]>=0
        w=m2(k,want((a or b)[3],(a or b)[1])[0]); f=bool(Ta[k[:2]]['limited'])
        if da and not db: G+=w; g+=1; full[0]+=f; full[1]+=w*f
        if db and not da: L+=w; l+=1; full[2]+=f; full[3]+=w*f; 
    print(grp,'gained',g,round(G),'m2; lost',l,round(L),'m2; of them in full tiles gained',full[0],round(full[1]),'lost',full[2],round(full[3]))
bad=[(k,round(v[2]/want(v[3],v[1])[0],3)) for k,v in Pa.items() if v[2]>=0 and want(v[3],v[1])[0]>50 and abs(v[2]/want(v[3],v[1])[0]-1)>1e-3]
print(len(bad),'roofs off by over 0.1%:',bad)
print('-----2')
for nm,P,T in (('before',Pb,Tb),('after',Pa,Ta)):
    for grp in ('sixteen','fresh'):
        inn=lambda n:(n in FRESH)==(grp=='fresh')
        r=[k for k,v in P.items() if inn(k[0]) and v[2]<0 and not v[0] and T[k[:2]]['invalid'] and want(v[3],v[1])[0]>1]
        nf=[k for k in r if not T[k[:2]]['limited']]
        print(nm,grp,'invalid in tiles with room',sum(v['invalid'] for k,v in T.items() if inn(k[0]) and not v['limited']),'undrawn parts with ground there',len(nf),nf[:6],'| invalid in full tiles',sum(v['invalid'] for k,v in T.items() if inn(k[0]) and v['limited']))
