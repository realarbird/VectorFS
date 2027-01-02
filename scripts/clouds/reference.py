#!/usr/bin/env python3
"""The layered clouds' rules, written apart from the Rust (docs/design/m8-layered-weather.md).

  reference.py pick METARS.csv.gz       40 real reports that cover the awkward cases, from NOAA's cache file
  reference.py layers < reports.tsv     the layers of each: with no model, and under MODEL
  reference.py fetch DIR                thirteen fields of three runs, and ecCodes' values of each
  reference.py places DIR               the model's clouds over 500 places of each run

`fetch` needs ecCodes and numpy, and `places` numpy. The first two need neither.
"""
import collections, csv, gzip, os, re, sys

RUNS = ['2026122418-9', '2026122406-9', '2026122500-3']
# A sky for the reports to stand under: cover, base and top.
MODEL = ((.5, 600., 1000.), (.4, 4500., 5600.), (.7, 9000., 11000.))
FT=.3048; AMOUNT={'FEW':.2,'SCT':.45,'BKN':.75,'OVC':1.,'VV':1.}
def layers(raw,elev,model=(None,None,None)):
    raw=raw.upper(); body=re.split(r'\b(?:TEMPO|BECMG|NOSIG|RMK)\b',raw)[0]    # not the forecast or the remarks after it
    said=sorted(((int(h)*100*FT,AMOUNT[a]) for a,h in re.findall(r'\b(FEW|SCT|BKN|OVC|VV)(\d{3})',body)),key=lambda v:v[0])
    said=[(min(b,20000.),c) for b,c in said]
    groups=[]
    for b,c in said:
        if groups and b-groups[-1][0]<150: groups[-1][1]=max(groups[-1][1],c)
        else: groups.append([b,c])
    out=[];open_=1.
    for b,c in groups:
        if open_==0: own=c                          # nothing shows past a full one, so as stated
        else:
            now=min(open_,1-c); own=1-now/open_; open_=now
        if own>=.02: out.append([elev+b,own,'r',None])
    words=[w.rstrip('=') for w in body.split()]; tops=[b for b,_ in said]
    if 'AUTO' in words or 'CLR' in words: reach=max([12000*FT]+tops)
    elif tops: reach=max(tops)
    elif 'SKC' in words: reach=float('inf')
    else: reach=5000*FT
    for m in model[1:]:
        if m and m[0]>=.02 and m[1]>=elev+reach and (not out or m[1]-out[-1][0]>=150): out.append([m[1],m[0],'m',m[2]-m[1]])
    low=[l for l in out if l[0]-elev<6000]; high=[l for l in out if l[0]-elev>=6000]
    high=[l for l in high if l[2]=='r'] or high
    cirrus=sorted(high,key=lambda l:(-l[1],l[0]))[:1]
    if cirrus:
        shows=1.
        for l in high: shows*=1-l[1]
        cirrus=[[cirrus[0][0],1-shows,*cirrus[0][2:]]]
    keep=sorted(sorted(low,key=lambda l:(-l[1],l[0]))[:3],key=lambda l:l[0])
    row=keep+cirrus; done=[]
    for i,(b,c,who,deep) in enumerate(row):
        k=0 if b<3660 else 1 if b<8117 else 2
        middle=i<len(keep) and b-elev>=2000         # altocumulus and its like is shallow (docs/design/m8-cloud-drawing.md)
        if who=='r': deep=model[k][2]-model[k][1] if model[k] else 500. if middle else 1500.
        t=b+deep
        if i+1<len(row): t=min(t,row[i+1][0]-100)
        done.append((b,max(t,b+150),c,who))
    return done[:len(keep)],done[len(keep):]


def pick(path):
    t=gzip.open(path,'rt',encoding='utf-8',errors='replace').read().split('\n'); i=next(k for k,l in enumerate(t) if l.startswith('raw_text')); rows=list(csv.reader(t[i:])); h=rows[0]; e=h.index('elevation_m')
    kinds=collections.OrderedDict(); 
    def put(k,r,n):
        v=kinds.setdefault(k,[]); 
        if len(v)<n and float(r[e])<9000 and all(r[0]!=x[0] for w in kinds.values() for x in w): v.append((r[0],float(r[e])))
    for r in rows[1:]:
        if len(r)<=e or not re.match(r'^-?\d+(\.\d+)?$',r[e]) or len(r[0])>150: continue
        raw=r[0]; whole=raw; raw=re.split(r'\b(?:TEMPO|BECMG|NOSIG|RMK)\b',raw)[0]; c=re.findall(r'\b(FEW|SCT|BKN|OVC|VV)(\d{3})',raw); w=raw.split(); d=[int(x[1])*100*FT for x in c]
        amounts=[x[0] for x in c]
        if len(c)>=4: put('four or more',r,3)
        if amounts==sorted(amounts,key=lambda a:AMOUNT[a]) and len(set(amounts))==3 and len(c)==3: put('three growing',r,3)
        if len(c)>1 and any(0<b-a<150 for a,b in zip(d,d[1:])): put('close together',r,3)
        if len(set(amounts))<len(amounts): put('the same twice',r,4)
        if amounts[:-1].count('OVC') : put('over a full one',r,3)
        if 'VV' in amounts: put('vertical visibility',r,2)
        if d and max(d)>=6000: put('high cloud',r,3)
        if 'CAVOK' in w: put('CAVOK',r,2)
        if not c:
            for k in ('SKC','CLR','NSC','NCD'):
                if k in w: put(k,r,2)
            if 'CLR' in w and 'AUTO' not in w: put('CLR without AUTO',r,2)
        if any(a>b for a,b in zip(d,d[1:])): put('out of order',r,2)
        if 'CB' in raw and c: put('with CB',r,1)
        if amounts in (['BKN','OVC'],['SCT','BKN']): put('two',r,3)
        if len(c)==1: put('one',r,3)
        if re.search(r'TEMPO.*(BKN|OVC|VV)\d',whole): put('a forecast after it',r,3)
        if d and d[0]==0: put('on the ground',r,1)
    for v in kinds.values():
        for raw, el in v:
            print(raw, el, sep='\t')


def text(sky):
    return ['|'.join('%.3f,%.3f,%.6f,%s' % l for l in part) or '-' for part in sky]


def table():
    for line in sys.stdin:
        raw, el = line.rstrip('\n').split('\t')[:2]
        print(raw, el, *text(layers(raw, float(el))), *text(layers(raw, float(el), MODEL)), sep='\t')


def fetch(D):
    import eccodes as e, numpy as np, urllib.request
    W=[('LCDC','low cloud layer'),('MCDC','middle cloud layer'),('HCDC','high cloud layer')]+[('PRES',c+' cloud '+b+' level') for c in('low','middle','high') for b in('bottom','top')]+[('PRMSL','mean sea level')]+[('HGT','%d mb'%l) for l in(850,500,250)]
    for run, h in (r.split('-') for r in RUNS):
        h = int(h)
        b='https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.%s/%s/atmos/gfs.t%sz.pgrb2.1p00.f%03d'%(run[:8],run[8:],run[8:],h)
        text=urllib.request.urlopen(b+'.idx',timeout=30).read().decode(); open(D+'%s-%d.idx'%(run,h),'w').write(text)
        rows=[l.split(':') for l in text.splitlines()]; total=0
        for name,at in W:
            hit=[i for i,r in enumerate(rows) if (r[3],r[4])==(name,at) and (('ave' in r[5])==(name=='PRES'))]
            assert len(hit)==1,(run,name,at,[rows[i] for i in hit]); i=hit[0]
            q=urllib.request.Request(b,headers={'Range':'bytes=%s-%d'%(rows[i][1],int(rows[i+1][1])-1)}); m=urllib.request.urlopen(q,timeout=60).read()
            f=D+'%s-%d-%s'%(run,h,(name+' '+at).replace(' ','_')); open(f+'.grib2','wb').write(m); total+=len(m)
            g=e.codes_new_from_message(m); e.codes_set(g,'missingValue',1e30); v=e.codes_get_values(g); v[v==1e30]=np.nan; v.astype('<f8').tofile(f+'.f8'); e.codes_release(g)
        print(run,h,len(W),'fields',total,'bytes', sorted({r[5] for r in rows if r[3]=='PRES' and 'cloud' in r[4]}))


def places(D):
    import numpy as np
    g=9.80665;R=287.05287;L=.0065
    def isa(p):
        p=np.asarray(p,float); return np.where(p>22632.06,288.15/L*(1-(p/101325.)**(R*L/g)),11000+R*(288.15-71.5)/g*np.log(22632.06/p))
    for run in RUNS:
        f=lambda n: np.fromfile(D+run+'-'+n.replace(' ','_')+'.f8','<f8').reshape(181,360)
        sea=f('PRMSL mean sea level'); H=[f('HGT %d mb'%l) for l in(850,500,250)]
        lp=np.stack([np.log(sea)]+[np.full_like(sea,np.log(l*100.)) for l in(850,500,250)]); add=np.stack([0-isa(sea)]+[h-isa(l*100.) for h,l in zip(H,(850,500,250))])
        def z(p):
            p=np.maximum(p,1e4); x=np.log(p); out=np.full(p.shape,np.nan)
            for k in range(3):
                lo=np.inf if k==0 else np.log((850,500)[k-1]*100.); hi=-np.inf if k==2 else np.log((850,500)[k]*100.)
                m=(x<lo)&(x>=hi) if k else (x>=hi)
                v=isa(p)+add[k]+(add[k+1]-add[k])*(x-lp[k])/(lp[k+1]-lp[k]); out=np.where(m,v,out)
            return 6356766*out/(6356766-out)
        C=[];B=[];T=[]
        for c in('low','middle','high'):
            cov=f({'low':'LCDC','middle':'MCDC','high':'HCDC'}[c]+' '+c+' cloud layer')/100; pb,pt=f('PRES %s cloud bottom level'%c),f('PRES %s cloud top level'%c)
            ok=(cov>0)&~np.isnan(pb)&(pb>pt); C.append(np.where(ok,cov,0)); B.append(np.where(ok,z(np.nan_to_num(pb,nan=5e4)),np.nan)); T.append(np.where(ok,z(np.nan_to_num(pt,nan=4e4)),np.nan))
        r=np.random.default_rng(7); places=[(90,10),(-90,200),(0,359.5),(0,-0.5),(45,180),(45,-180),(12.25,-77.75)]+[(float(a),float(b)) for a,b in zip(np.degrees(np.arcsin(r.uniform(-1,1,493))),r.uniform(-180,180,493))]
        with open(D+run+'.places','w') as o:
            for la,lo in places:
                y=90-la; x=lo%360; j=min(int(y),179); i=min(int(x),359); a,b=y-j,x-i; row=[repr(la),repr(lo)]
                W=[(j,i,(1-a)*(1-b)),(j,(i+1)%360,(1-a)*b),(j+1,i,a*(1-b)),(j+1,(i+1)%360,a*b)]
                for k in range(3):
                    h=[(w,B[k][q,s],T[k][q,s],C[k][q,s]) for q,s,w in W if C[k][q,s]>0 and w>0]; n=sum(w for w,*_ in h)
                    row+= ['-','-','-'] if not n else ['%.6f'%sum(w*c for w,_,_,c in h),'%.3f'%(sum(w*b for w,b,_,_ in h)/n),'%.3f'%(sum(w*t for w,_,t,_ in h)/n)]
                o.write('\t'.join(row)+'\n')


if __name__ == '__main__':
    what = sys.argv[1] if len(sys.argv) > 1 else ''
    if what == 'pick':
        pick(sys.argv[2])
    elif what == 'layers':
        table()
    elif what in ('fetch', 'places'):
        {'fetch': fetch, 'places': places}[what](os.path.join(sys.argv[2], ''))
    else:
        sys.exit(__doc__)
