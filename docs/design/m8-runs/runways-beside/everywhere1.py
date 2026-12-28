"""How many runways there are, and in which parts: the class column alone."""
import sys,json; sys.path.insert(0,'SIDE')
import overture as o, pyarrow.parquet as pq
want=[]; n=0; more=0
for k,s,e in o.files():
    f=pq.ParquetFile(o.Remote(k,s)); m=f.metadata
    cols=[i for i in range(m.num_columns) if m.row_group(0).column(i).path_in_schema.split('.')[0] in ('geometry','sources','source_tags','id')]
    for g in range(m.num_row_groups):
        c=f.read_row_group(g,columns=['class']).column('class').to_pylist().count('runway')
        if c: want.append((k,g,c)); n+=c; more+=sum(m.row_group(g).column(i).total_compressed_size for i in cols)
    print(k.split('part-')[1][:5],'groups with runways',len(want),'runways',n,'to read for them %.0f MB'%(more/1e6),o.total,flush=True)
json.dump(want,open(o.D+'groups.json','w'))
