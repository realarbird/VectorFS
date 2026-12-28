import csv, hashlib, json, math, os, subprocess, sys, time
# Kept as the record of what was asked. Not to be run again: no agent asks an Overpass server before the
# user has agreed to a contact (docs/cloud/COORDINATION.md, 28 December).
sys.exit("sample.py: no requests to Overpass servers; see docs/cloud/COORDINATION.md")
S='/tmp/claude-0/s/850839146423/scratchpad/'
code={}
for l in open(S+'airports.tsv'):
    f=l.rstrip('\n').split('\t')
    for c in f[:5]:
        if c: code.setdefault(c,f[0])
rw={}
for l in open(S+'table.tsv'):
    f=l.rstrip('\n').split('\t'); a=[int(x)/1e7 for x in f[2:6]]; rw.setdefault(f[0],[]).append((f[1],*a,int(f[6]),f[11]))
side={}
for l in open('beside.txt'):
    f=l.split()
    if f and f[0]=='BESIDE' and f[2]!='none': side[f[1]]=float(f[2])
def L(r): return math.hypot((r[3]-r[1])*111132,(r[4]-r[2])*111320*math.cos(math.radians(r[1])))
def ok(c):
    k=code.get(c)
    if k not in rw: return False
    r=max(rw[k],key=L); return r[6] in('Asphalt','Concrete') and L(r)>=700
print(len(side), sum(ok(c) for c in side))
h=lambda c: hashlib.sha256(('beside'+c).encode()).hexdigest()
pick=[]
for lo,hi,n in ((100,2000,25),(50,100,20),(30,50,15),(10,30,15),(0,5,15)):
    c=sorted((c for c in side if lo<=side[c]<hi and ok(c)),key=h); print(lo,hi,len(c)); pick+=[(c1,lo) for c1 in c[:n]]
out=[]
for c,lo in pick:
    k=code[c]; r=max(rw[k],key=L); name=f'osm/a_{c}.json'
    if not os.path.exists(name):
        q='[out:json][timeout:40];way["aeroway"~"^(runway|taxiway|apron)$"](around:3500,%.5f,%.5f);out tags geom;'%((r[1]+r[3])/2,(r[2]+r[4])/2)
        for t in range(4):
            p=subprocess.run(['curl','-sS','-m','60','-A','overpass-query/1.0','--compressed','--data-urlencode','data='+q,'-o','osm/part','https://overpass.private.coffee/api/interpreter'],capture_output=True)
            try: j=json.load(open('osm/part')); assert 'remark' not in j; os.rename('osm/part',name); break
            except Exception: time.sleep(8*(t+1))
        time.sleep(1.5)
    out.append((c,lo,side[c],k,*r)); 
json.dump(out,open('sample.json','w')); print(len(out),sum(os.path.exists(f'osm/a_{o[0]}.json') for o in out))
