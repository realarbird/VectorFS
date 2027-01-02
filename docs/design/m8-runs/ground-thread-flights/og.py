"""OG3, OG4 and OG5 (docs/design/m8-ground-off-the-main-thread.md) from gates8.sh. usage: [P=r1] og.py FOLDER ROUNDS [PLACE...], P being how the flights' names begin
"t" builds on the thread, "f" in the frame. The building's part is "prepare terrain/building" and "prepare terrain/putting in" together, in both."""
import os, sys; P=os.environ.get("P","og"); F=sys.argv[1].rstrip("/")+"/"; sys.path.insert(0,F); import read; from concurrent.futures import ProcessPoolExecutor
mean=lambda v: sum(v)/len(v) if v else float("nan")
def at(v,q): v=sorted(v); return v[min(len(v)-1,int(len(v)*q))] if v else float("nan")
B="prepare terrain/the building"
STEADY={"prepare terrain/shadow casters","recording/finish","prepare terrain/choosing","recording/geometry","recording/shadows","prepare terrain/draw list","prepare cockpit/rest"}  # as fine.py of the ranked list
def get(n):
    r=read.Run(F+n+".tsv.gz")
    for f in r.all:
        two=[f[3].pop(k,(0.0,0.0)) for k in ("prepare terrain/building","prepare terrain/putting in")]; f[3][B]=(two[0][0]+two[1][0],two[0][1]+two[1][1])
    rel=next(f[1] for f in r.all if "release;" in f[5]); fl=[f for f in r.all if f[1]>=rel]; o={}
    b=[sum(f[3][B]) for f in fl]; o["building 99%"]=at(b,.99); o["building worst"]=max(b); o["building over 0.5 ms, % of frames"]=100*sum(x>0.5 for x in b)/len(b)
    lb=[sum(f[3][B]) for f in r.all if f[0]=="loading"]; o["building worst, loading"]=max(lb or [0])
    o["frames"]=len(fl); o["middle frame"]=at([f[2] for f in fl],.5); row=0.0; hit=0
    for p in ("standing","taking off","to the city","over the city"): o["middle frame, "+p]=at([f[2] for f in fl if f[0]==p],.5)
    for i,f in enumerate(r.all):
        if f[0] in ("before","loading"): continue
        usual,parts=r.ordinary(i)
        if f[2]-usual<=read.LIMIT: continue
        over=sorted(((sum(v)-parts.get(k,0.0),k) for k,v in f[3].items()),reverse=True)
        if sum(x for x,k in over if k in STEADY)>0.5*(f[2]-usual): continue
        if over[0][1]==B: row+=f[2]-usual; hit+=1
    o["row 1, ms"]=row; o["row 1, frames"]=hit
    s=lambda k,ff=fl: sum(f[4].get(k,0) for f in ff)
    for k in ("camera fell, let go","camera fell, let go earlier","camera fell, never built","shadows fell, let go","shadows fell, let go earlier","shadows fell, never built"): o[k]=s(k)
    came,gone=[],[]
    for f in fl:
        for part in f[5].split("|") if "waited " in f[5] else []:
            if "waited " in part:
                w=part[part.index("waited ")+7:]; c,_,g=w.partition("; given up "); came+=[float(x) for x in c.split(",") if x.strip()]; gone+=[float(x) for x in g.split("|")[0].split(",") if x.strip()]
    o["pieces that came"]=len(came); o["waited, middle ms"]=at(came,.5); o["waited, longest tenth from, ms"]=at(came,.9); o["waited, longest ms"]=max(came or [0]); o["waited, mean of the longest tenth, ms"]=mean(sorted(came)[int(len(came)*.9):])
    o["given up before they came"]=len(gone); o["a frame, middle ms"]=at([(y[1]-x[1])*1000 for x,y in zip(fl,fl[1:])],.5)
    q=next((i for i,f in enumerate(fl) if f[4].get("pending",1)==0),None); o["until nothing is pending, s"]=fl[q][1]-rel if q is not None else float("nan")
    q=next((i for i,f in enumerate(fl) if f[4].get("pending pieces",1)==0),None); o["until no piece is pending, s"]=fl[q][1]-rel if q is not None else float("nan")
    la=next((f[1] for f in r.all if "launch " in f[5]),float("nan")); seat=next((f[1] for f in r.all if f[1]>rel and "view: seat" in f[5]),rel+20)
    o["from the launch to the release, s"]=rel-la; still=[f[1]-rel for f in fl if f[1]<seat and f[4].get("pending",0)>0]; o["last pending before the view changes, s"]=max(still or [0])
    o["pieces built"]=s("nodes"); o["finished, no longer wanted"]=s("finished, no longer wanted"); fin=s("finished"); o["finished, ms till taken, mean"]=s("finished, ms till taken")/fin if fin else float("nan")
    return n,o
if __name__=="__main__":
    rounds=sys.argv[2].split(","); places=sys.argv[3:] or ["jac","jfk","full"]
    names=[f"{P}-{p}-{i}-{w}" for p in places for i in rounds for w in "tf"]
    with ProcessPoolExecutor(4) as e: G=dict(e.map(get,names))
    for p in places:
        print(f"== {p}: in the frame | on the thread | the difference, flight by flight")
        for k in G[f"{P}-{p}-{rounds[0]}-t"]:
            f=[G[f"{P}-{p}-{i}-f"][k] for i in rounds]; t=[G[f"{P}-{p}-{i}-t"][k] for i in rounds]
            print(f"{k:44} {mean(f):9.2f} ({' '.join(f'{x:.2f}' for x in f)}) | {mean(t):9.2f} ({' '.join(f'{x:.2f}' for x in t)}) | {mean(t)-mean(f):+.2f}")
