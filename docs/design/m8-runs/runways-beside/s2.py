"""For each airport of the sample: the clearest recent Sentinel-2 scene over it, cut to the airport. Contains modified Copernicus Sentinel data."""
import io, json, math, os, sys, subprocess, struct
import numpy as np, tifffile
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/850839146423/scratchpad/side/'
def get(url, a=None, b=None):
    c=['curl','-sS','--fail','-m','120','--retry','3',url]+(['-r',f'{a}-{b}'] if a is not None else [])
    r=subprocess.run(c,capture_output=True); 
    if r.returncode: raise IOError(r.stderr[-200:])
    return r.stdout
class Http(io.RawIOBase):
    def __init__(s,url): s.url=url; s.pos=0; s.block={}; s.size=1<<33
    def seekable(s): return True
    def readable(s): return True
    def tell(s): return s.pos
    def seek(s,o,w=0): s.pos=o if w==0 else s.pos+o if w==1 else s.size+o; return s.pos
    def read(s,n=-1):
        B=1<<18; out=b''
        while len(out)<n:
            k=s.pos//B
            if k not in s.block: s.block[k]=get(s.url,k*B,k*B+B-1)
            d=s.block[k][s.pos-k*B:s.pos-k*B+n-len(out)]
            if not d: break
            out+=d; s.pos+=len(d)
        return out
    def readinto(s,b): d=s.read(len(b)); b[:len(d)]=d; return len(d)
def utm(lat,lon,zone,north):
    a=6378137.0; f=1/298.257223563; k=0.9996; e2=f*(2-f); n=f/(2-f)
    la=math.radians(lat); lo=math.radians(lon-(zone*6-183))
    e=math.sqrt(e2); t=math.sinh(math.atanh(math.sin(la))-e*math.atanh(e*math.sin(la)))
    xi=math.atan2(t,math.cos(lo)); et=math.asinh(math.sin(lo)/math.hypot(t,math.cos(lo)))
    A=a/(1+n)*(1+n*n/4+n**4/64); al=[n/2-2*n*n/3+5*n**3/16,13*n*n/48-3*n**3/5,61*n**3/240]
    x=et+sum(al[j]*math.cos(2*(j+1)*xi)*math.sinh(2*(j+1)*et) for j in range(3)); y=xi+sum(al[j]*math.sin(2*(j+1)*xi)*math.cosh(2*(j+1)*et) for j in range(3))
    return 500000+k*A*x, k*A*y+(0 if north else 1e7)
def scene(lat,lon,half):
    q={"collections":["sentinel-2-l2a"],"intersects":{"type":"Point","coordinates":[lon,lat]},"datetime":"2024-01-01T00:00:00Z/2026-12-20T00:00:00Z","query":{"eo:cloud_cover":{"lt":12}},"sortby":[{"field":"properties.eo:cloud_cover","direction":"asc"}],"limit":12}
    r=subprocess.run(['curl','-sS','-m','60','--retry','3','-H','Content-Type: application/json','-d',json.dumps(q),'https://earth-search.aws.element84.com/v1/search'],capture_output=True)
    best=None; tried=0
    for f in json.loads(r.stdout)['features']:
        p=f['properties']; url=f['assets']['visual']['href']; 
        if not url.startswith('https'): continue
        epsg=p.get('proj:epsg') or int(str(p.get('proj:code')).split(':')[1]); 
        x,y=utm(lat,lon,epsg%100,epsg//100==326)
        t=tifffile.TiffFile(Http(url)); pg=t.pages[0]; sx,sy,_=pg.tags['ModelPixelScaleTag'].value; tp=pg.tags['ModelTiepointTag'].value
        c=(x-tp[3])/sx; r0=(tp[4]-y)/sy; h=int(half/sx)
        if not(h<=c<pg.imagewidth-h and h<=r0<pg.imagelength-h): continue
        tw,tl=pg.tilewidth,pg.tilelength; nx=(pg.imagewidth+tw-1)//tw; c0,r1=int(c)-h,int(r0)-h
        img=np.zeros((2*h,2*h,3),np.uint8)
        for ty in range(r1//tl,(r1+2*h-1)//tl+1):
            for tx in range(c0//tw,(c0+2*h-1)//tw+1):
                i=ty*nx+tx; d=get(url,pg.dataoffsets[i],pg.dataoffsets[i]+pg.databytecounts[i]-1); a=pg.decode(d,i,jpegtables=pg.jpegtables)[0][0]
                ys,xs=max(ty*tl,r1),max(tx*tw,c0); ye,xe=min(ty*tl+a.shape[0],r1+2*h),min(tx*tw+a.shape[1],c0+2*h)
                img[ys-r1:ye-r1,xs-c0:xe-c0]=a[ys-ty*tl:ye-ty*tl,xs-tx*tw:xe-tx*tw]
        if (img.sum(2)==0).mean()>0.02 or (img.min(2)>=250).mean()>0.25: continue
        cut=img[h//2:3*h//2,h//2:3*h//2]; white=float((cut.min(2)>=190).mean()); g=(img,dict(white=white,id=f['id'],cloud=p['eo:cloud_cover'],zone=epsg%100,north=epsg//100==326,x0=tp[3]+c0*sx,y0=tp[4]-r1*sy,px=sx)); tried+=1
        if best is None or white<best[1]['white']: best=g
        if white<0.004 or tried>=5: break
    return best
def one(o):
    c,lo,side,k,rid,a,b,c2,d,w,surf=o; name=S+'s2/'+c
    if os.path.exists(name+'.npz'): return c+' there'
    try:
        half=max(1200,math.hypot((c2-a)*111132,(d-b)*111320*math.cos(math.radians(a)))/2+side+400)
        g=scene((a+c2)/2,(b+d)/2,half)
        if g is None: return c+' no scene'
        np.savez_compressed(name+'.npz',img=g[0]); json.dump(g[1],open(name+'.json','w')); return f"{c} {g[1]['id']} {g[1]['cloud']:.1f}%"
    except Exception as e: return f'{c} {type(e).__name__} {str(e)[:150]}'
if __name__=='__main__':
    names=sys.argv[1:]; src=json.load(open(S+'list.json')); src=[o for o in src if not names or o[0] in names]
    with ThreadPoolExecutor(3) as p:
        for l in p.map(one,src): print(l,flush=True)
