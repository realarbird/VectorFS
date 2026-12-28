"""Fetches the elevation and map tiles of airports' areas, for low_ground.rs (vfs-world's tests).

fetch.py <list.tsv> <folder>: <list.tsv> is what `list_the_airports` writes. Each tile goes to
<folder>/<x>-<y>.png and <folder>/<x>-<y>.pbf, at z14; one that's there already isn't fetched again.
"""
import sys,os,subprocess,concurrent.futures as cf
# Kept as the record of what was fetched on 26 December 2026. Not to be run again: OpenFreeMap's terms
# forbid collecting its tiles by a script (docs/cloud/COORDINATION.md, 28 December).
sys.exit("fetch.py: no script fetches tiles from OpenFreeMap; see docs/cloud/COORDINATION.md")
LIST,OUT=sys.argv[1:3]
PNG="https://elevation-tiles-prod.s3.amazonaws.com/terrarium/14/%d/%d.png"
PBF="https://tiles.openfreemap.org/planet/20261220_080001_pt/14/%d/%d.pbf"
want=set()
for line in open(LIST):
    f=line.rstrip('\n').split('\t')
    x0,y0,x1,y1=map(int,f[3].split())
    want|={(x,y) for x in range(x0,x1+1) for y in range(y0,y1+1)}
os.makedirs(OUT,exist_ok=True)
def get(job):
    url,path=job
    if os.path.exists(path): return 0
    r=subprocess.run(["curl","-sS","--compressed","--fail","-m","60","--retry","4","-o",path+".part",url],capture_output=True)
    if r.returncode: return f"{url} {r.stderr[-120:]}"
    os.rename(path+".part",path); return 1
jobs=[(u%k,f"{OUT}/{k[0]}-{k[1]}.{e}") for k in sorted(want) for u,e in((PNG,"png"),(PBF,"pbf"))]
with cf.ThreadPoolExecutor(8) as pool: r=list(pool.map(get,jobs))
bad=[v for v in r if isinstance(v,str)]
print(len(want),"tiles,",sum(1 for v in r if v==1),"files fetched,",len(bad),"failed"); print(*bad[:10],sep="\n")
