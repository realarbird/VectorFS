"""For each runway to be looked at: up to seven clear days of Sentinel-2 over it since 2024, cut to it, one airport and one request at a
time. Kept as days/CODE_NUMBER.npz. Contains modified Copernicus Sentinel data 2024 to 2026."""
import json,math,os,sys,subprocess,time
import numpy as np,tifffile
sys.path.insert(0,'SIDE'); from s2 import Http,get,utm,S
os.makedirs(S+'days',exist_ok=True); DAYS=7; BRIGHT=0; CLOUD=20; LIMIT=30
if 'again' in sys.argv: BRIGHT,CLOUD,LIMIT=1,60,80   # for those with under three days: bright ground too where the whole scene has under 1% of cloud, and cloudier scenes
def search(lat,lon,cloud):
    q={"collections":["sentinel-2-l2a"],"intersects":{"type":"Point","coordinates":[lon,lat]},"datetime":"2024-01-01T00:00:00Z/2026-12-20T00:00:00Z","query":{"eo:cloud_cover":{"lt":cloud}},"sortby":[{"field":"properties.eo:cloud_cover","direction":"asc"}],"limit":LIMIT}
    r=subprocess.run(['curl','-sS','--fail','-m','60','--retry','3','-H','Content-Type: application/json','-d',json.dumps(q),'https://earth-search.aws.element84.com/v1/search'],capture_output=True)
    if r.returncode: raise IOError(r.stderr[-200:])
    return json.loads(r.stdout)['features']
def cut(f,lat,lon,half):
    p=f['properties']; url=f['assets']['visual']['href']
    if not url.startswith('https'): return None
    epsg=p.get('proj:epsg') or int(str(p.get('proj:code')).split(':')[1]); x,y=utm(lat,lon,epsg%100,epsg//100==326)
    t=tifffile.TiffFile(Http(url)); pg=t.pages[0]; sx,sy,_=pg.tags['ModelPixelScaleTag'].value; tp=pg.tags['ModelTiepointTag'].value
    c=(x-tp[3])/sx; r0=(tp[4]-y)/sy; h=int(half/sx)
    if not(h<=c<pg.imagewidth-h and h<=r0<pg.imagelength-h): return None
    tw,tl=pg.tilewidth,pg.tilelength; nx=(pg.imagewidth+tw-1)//tw; c0,r1=int(c)-h,int(r0)-h; img=np.zeros((2*h,2*h,3),np.uint8)
    for ty in range(r1//tl,(r1+2*h-1)//tl+1):
        for tx in range(c0//tw,(c0+2*h-1)//tw+1):
            i=ty*nx+tx; a=pg.decode(get(url,pg.dataoffsets[i],pg.dataoffsets[i]+pg.databytecounts[i]-1),i,jpegtables=pg.jpegtables)[0][0]
            ys,xs=max(ty*tl,r1),max(tx*tw,c0); ye,xe=min(ty*tl+a.shape[0],r1+2*h),min(tx*tw+a.shape[1],c0+2*h)
            img[ys-r1:ye-r1,xs-c0:xe-c0]=a[ys-ty*tl:ye-ty*tl,xs-tx*tw:xe-tx*tw]
    if (img.sum(2)==0).mean()>.02 or p['eo:cloud_cover']>=BRIGHT and (img.min(2)>=190).mean()>.1: return None  # bright: a cloud, but for sand under a clear sky
    return img,dict(id=f['id'],zone=epsg%100,north=epsg//100==326,x0=tp[3]+c0*sx,y0=tp[4]-r1*sy,px=sx)
if __name__=='__main__':
    todo=json.load(open(S+'first.json')); n=0
    for o in todo:
        k,num,a,b,c,d,w,side,turn,way=o; name=S+'days/%s_%s'%(k,num.replace('/','-'))
        if os.path.exists(name+'.json') and not ('again' in sys.argv and len(json.load(open(name+'.json')))<3): continue
        t0=time.time()
        try:
            half=max(700,math.hypot((c-a)*111132,(d-b)*111320*math.cos(math.radians(a)))/2+side+300); lat,lon=(a+c)/2,(b+d)/2
            got=[]; seen=set()
            for f in search(lat,lon,CLOUD):
                day=f['properties']['datetime'][:10]
                if day in seen: continue
                g=cut(f,lat,lon,half)
                if g is None or got and (g[1]['zone'],g[1]['x0'],g[1]['y0'])!=(got[0][1]['zone'],got[0][1]['x0'],got[0][1]['y0']): continue
                seen.add(day); got.append(g)
                if len(got)==DAYS: break
            if got: np.savez_compressed(name+'.npz',img=np.stack([g[0] for g in got]))
            json.dump([g[1] for g in got],open(name+'.json','w')); n+=1
            print(k,num,len(got),'days, %.0f s'%(time.time()-t0),flush=True)
        except Exception as e: print(k,num,type(e).__name__,str(e)[:150],flush=True)
    print('exit',n)
