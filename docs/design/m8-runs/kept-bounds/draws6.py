import sys; sys.path.insert(0,"/tmp/claude-0/s/624733534552/scratchpad/flash"); import read
F="/tmp/claude-0/s/624733534552/scratchpad/flash/"; mid=read.middle; mean=lambda v: sum(v)/len(v)
for k in ("big","small"):
    for b in ("5k","7k","8k"):
        X=[]
        for i in range(1,5):
            r=read.Run(F+f"gn6-{k}-{i}-{b}.tsv.gz"); rel=next(f[1] for f in r.all if "release;" in f[5]); fr=[f for f in r.all if f[1]>=rel and f[0]=="taking off"]
            X.append([mean([f[4].get(c,0) for f in fr]) for c in ("draws in all","nodes drawn","pictures")]+[mid([sum(f[3].get("recording/finish",(0,0))) for f in fr]),mid([f[3].get("recording/finish",(0,0))[0] for f in fr]),mid([f[3].get("recording/finish",(0,0))[1] for f in fr]),len(fr)])
        print(k,b,"draws %.0f, pieces drawn %.0f, pictures %.2f, finish %.2f (own %.2f, waiting %.2f), frames %.0f"%tuple(mean([x[j] for x in X]) for j in range(7)))
