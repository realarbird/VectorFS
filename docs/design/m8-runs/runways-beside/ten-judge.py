import json,struct,math
S='SIDE/'
R=json.load(open(S+'overture/ten.json')); by={}
def geo(h):
    b=bytes.fromhex(h); e='<' if b[0]==1 else '>'; k=struct.unpack(e+'I',b[1:5])[0]
    if k==2:
        n=struct.unpack(e+'I',b[5:9])[0]; v=struct.unpack(e+'%dd'%(2*n),b[9:9+16*n]); return 'line',list(zip(v[::2],v[1::2]))
    return {1:'point',3:'area',6:'areas'}.get(k,k),[]
for r in R:
    for s in r['sources']:
        rid=s['record_id'] or ''; by.setdefault(rid.split('@')[0],[]).append((r,s))
def d(a,b): return math.hypot((a[0]-b[0])*math.cos(math.radians(a[1]))*111320,(a[1]-b[1])*110574)
seen=set()
for c in 'OIBS HEBR WASS LFMD LIRE HE32 RPMS VEAT VOAT 83FL'.split():
    w=[e for e in json.load(open(S+'osm/a_%s.json'%c))['elements'] if e['type']=='way' and e.get('tags',{}).get('aeroway')=='runway']
    for e in w:
        h=by.get('w%d'%e['id'],[]); seen.add('w%d'%e['id'])
        if not h: print(c,e['id'],e['tags'].get('ref'),'NONE'); continue
        r,s=h[0]; kind,g=geo(r['geometry']); m=[(p['lon'],p['lat']) for p in e['geometry']]
        ends=max(d(m[0],g[0]),d(m[-1],g[-1])) if g else None
        T=dict(r['source_tags'] or [])
        tags={k:(e['tags'].get(k),T.get(k)) for k in ('ref','width','surface') if e['tags'].get(k)!=T.get(k)}
        print(c,e['id'],e['tags'].get('ref'),'records',len(h),kind,'ends %.3f m'%ends if ends is not None else '-','points',len(m),len(g),'tags differ' if tags else 'tags same',tags or '',s['record_id'],s['update_time'],r['subtype'],r['version'])
for k,h in by.items():
    if k not in seen: r,s=h[0]; print('EXTRA',r['at'],s['record_id'],s['dataset'],geo(r['geometry'])[0],r['source_tags'],s['update_time'],r['bbox'])
print(len(R),'records'); print(R[0]['sources'],R[0]['source_tags'])
