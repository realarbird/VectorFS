"""The ten airports: every record of class "runway" within 5 km of one of OpenStreetMap's ways there."""
import sys,json; sys.path.insert(0,'SIDE')
import overture as o, pyarrow.parquet as pq
TEN='OIBS HEBR WASS LFMD LIRE HE32 RPMS VEAT VOAT 83FL'.split()
box={}
for c in TEN:
    w=[e for e in json.load(open('SIDE/osm/a_%s.json'%c))['elements'] if e['type']=='way' and e.get('tags',{}).get('aeroway')=='runway']
    la=[p['lat'] for e in w for p in e['geometry']]; lo=[p['lon'] for e in w for p in e['geometry']]
    box[c]=(min(lo)-.05,min(la)-.05,max(lo)+.05,max(la)+.05)
out=[]; groups=0
for k,s,e in o.files():
    f=pq.ParquetFile(o.Remote(k,s)); m=f.metadata
    n={m.row_group(0).column(i).path_in_schema:i for i in range(m.num_columns)}
    for g in range(m.num_row_groups):
        r=m.row_group(g); st=lambda c:r.column(n[c]).statistics
        b=(st('bbox.xmin').min,st('bbox.ymin').min,st('bbox.xmax').max,st('bbox.ymax').max)
        near=[c for c,q in box.items() if b[0]<=q[2] and b[2]>=q[0] and b[1]<=q[3] and b[3]>=q[1]]
        if not near: continue
        groups+=1
        if 'runway' not in f.read_row_group(g,columns=['class']).column('class').to_pylist(): continue
        t=f.read_row_group(g,columns=['id','class','subtype','bbox','geometry','sources','source_tags','surface','version'])
        for row in t.filter([x=='runway' for x in t.column('class').to_pylist()]).to_pylist():
            b=row['bbox']
            hit=[c for c in near if b['xmin']<=box[c][2] and b['xmax']>=box[c][0] and b['ymin']<=box[c][3] and b['ymax']>=box[c][1]]
            if hit: row['at']=hit; row['geometry']=row['geometry'].hex(); row['file']=k.split('/')[-1]; row['group']=g; out.append(row)
    print(k.split('part-')[1][:5],groups,len(out),o.total,flush=True)
json.dump(out,open(o.D+'ten.json','w'),default=str,indent=0)
