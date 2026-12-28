"""The extract of OpenStreetMap's runways, as it would be: a line each, sorted: the way, its first and last point in 1e-7 degrees, its
number, width, surface, and whether it's an area. Prints its size and SHA-256."""
import json,struct,hashlib,gzip
S='SIDE/'
rows=[]
for l in open(S+'overture/runways.jsonl'):
    r=json.loads(l); b=bytes.fromhex(r['geometry']); e='<' if b[0]==1 else '>'; t=dict(r['source_tags'] or [])
    if struct.unpack(e+'I',b[1:5])[0]!=2: continue
    n=struct.unpack(e+'I',b[5:9])[0]; v=struct.unpack(e+'%dd'%(2*n),b[9:9+16*n])
    w=next((s['record_id'].split('@')[0] for s in r['sources'] if (s.get('record_id') or '')[:1] in 'wr'),r['id'])
    clean=lambda k:' '.join(str(t.get(k) or '').split())
    rows.append('\t'.join([w,*('%d'%round(x*1e7) for x in (v[1],v[0],v[-1],v[-2])),clean('ref'),clean('width'),clean('surface'),clean('area')]))
rows.sort(); d=('\n'.join(rows)+'\n').encode(); open(S+'overture/extract.tsv','wb').write(d)
z=gzip.compress(d,9,mtime=0); print(len(rows),'runways,',len(d),'bytes,',len(z),'packed, SHA-256',hashlib.sha256(d).hexdigest())
