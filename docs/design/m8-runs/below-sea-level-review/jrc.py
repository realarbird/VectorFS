"""What the JRC's Global Surface Water (1984-2021, tiles2021) says of the patches look.patch writes to dry-patches.txt.

jrc.py <folder>: under half and over half are the share of the years' looks that found water. Red falls from 252 at 1% to 0 at 100%.
"""
import os, subprocess, sys
from PIL import Image
S=sys.argv[1]; cache=S+"/gsw/"
tiles={}
def tile(kind,x,y):
    k=(kind,x,y)
    if k not in tiles:
        p=f"{cache}{kind}-{x}-{y}.png"
        if not os.path.exists(p):
            r=subprocess.run(["curl","-sS","--fail","-m","40","--retry","3","-o",p,f"https://storage.googleapis.com/global-surface-water/tiles2021/{kind}/13/{x}/{y}.png"],capture_output=True)
        tiles[k]=Image.open(p).convert("RGBA").load() if os.path.exists(p) else None
    return tiles[k]
cur=None
def flush():
    if not cur: return
    head,pts=cur; n=len(pts); none=low=high=0; seas=0; miss=0
    for x,y in pts:
        x//=2;y//=2
        t=tile("occurrence",x//256,y//256)
        if t is None: miss+=1; continue
        o=t[x%256,y%256]
        if o[3]==0: none+=1
        elif o[0]>127: low+=1
        else: high+=1
        s=tile("seasonality",x//256,y//256)
        if s is not None and s[x%256,y%256][3]>0: seas+=1
    print("%-34s never %3d%%  under half %3d%%  over half %3d%%  water in 2021 %3d%%  miss %d"%(head,100*none/n,100*low/n,100*high/n,100*seas/n,miss),flush=True)
for l in open(S+"/dry-patches.txt"):
    if l[0]=="P":
        flush(); f=l.split(); big=float(f[4])*float(f[5])/100
        cur=(" ".join(f[2:]),[]) if (big>2 or int(f[5])>40) else None
    elif cur: cur[1].append(tuple(map(int,l.split())))
flush()
