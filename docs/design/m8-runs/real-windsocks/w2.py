# Gate W2: socks.py's own count (its nearest runway, its flat distance), tourists' ones left out, against the file.
import gzip,runpy,io,contextlib,sys
S='/tmp/claude-0/s/087324459038/scratchpad/'
with contextlib.redirect_stdout(io.StringIO()): g=runpy.run_path(S+'kbos/socks.py')
mine={i for v in g['near'].values() for i,p,q,w,t in v if 'tourism' not in t}
tour={i for v in g['near'].values() for i,p,q,w,t in v if 'tourism' in t}
rows=[l.split(',') for l in gzip.open('/home/user/vfs-s5/crates/vfs-world/data/windsocks/windsocks.csv.gz','rt') if l[0]!='#']
ids=[int(r[0]) for r in rows]
print('socks.py',len(mine),'and',len(tour),"for tourists; the file",len(ids),'| only in socks.py',mine-set(ids),'| only in the file',set(ids)-mine)
print('in order, none twice',all(a<b for a,b in zip(ids,ids[1:])))
at={e['id']:(e['lat'],e['lon']) for e in g['E']}
print('places the same',all(abs(at[i][0]-float(r[1]))<6e-8 and abs(at[i][1]-float(r[2]))<6e-8 for i,r in zip(ids,rows)))
print('airports with one (its nearest)',len({a for a,v in g['near'].items() if any('tourism' not in x[4] for x in v)}))
