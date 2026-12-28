"""Fetches the map's tiles and the elevation of the places in dry-wanted.txt, which look.patch's claude2_tiles_within_1_km writes.

fetch.py <folder>
"""
import concurrent.futures as cf, os, subprocess, sys
# Kept as the record of what was fetched on 27 December 2026. Not to be run again: OpenFreeMap's terms
# forbid collecting its tiles by a script (docs/cloud/COORDINATION.md, 28 December).
sys.exit("fetch.py: no script fetches tiles from OpenFreeMap; see docs/cloud/COORDINATION.md")
S=sys.argv[1]; OUT=S+"/low"
want=[l.split() for l in open(S+"/dry-wanted.txt")]
def get(job):
    url,path=job
    r=subprocess.run(["curl","-sS","--compressed","--fail","-m","60","--retry","4","-o",path+".part",url],capture_output=True)
    if r.returncode: return url+" "+r.stderr[-100:].decode()
    os.rename(path+".part",path); return ""
jobs=[]
for x,y in want:
    for ext,url in (("pbf","https://tiles.openfreemap.org/planet/20261220_080001_pt/14/%s/%s.pbf"),("png","https://s3.amazonaws.com/elevation-tiles-prod/terrarium/14/%s/%s.png")):
        p=f"{OUT}/{x}-{y}.{ext}"
        if not os.path.exists(p): jobs.append((url%(x,y),p))
print(len(want),"wanted",len(jobs),"to fetch",flush=True)
with cf.ThreadPoolExecutor(8) as pool:
    bad=[b for b in pool.map(get,jobs) if b]
print(len(bad),"failed",*bad[:10],sep="\n")
