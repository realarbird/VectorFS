"""Gates 1, 3 and 4 of docs/design/m8-runways-beside.md, and the numbers the lead asked for, from moved.tsv and left.tsv."""
import json,collections
S='WORK/'; D=S+'side/'
T=lambda f:[l.rstrip('\n').split('\t') for l in open(f)]
M={(f[0],f[1]):f for f in T(D+'moved.tsv')}; L={(f[0],f[1]):f for f in T(D+'left.tsv')}; rw={(f[0],f[1]):f for f in T(S+'table.tsv')}
assert not set(M)&set(L) and set(M)|set(L)==set(rw); print('gate 1: every one of',len(rw),'is in one list:',len(M),'moved,',len(L),'left')
off=collections.defaultdict(list)
for f in T(D+'count.tsv'):
    if f[2]=='off to the side' and abs(float(f[4]))>=max(15,int(rw[f[0],f[1]][8])/20): off[f[0]].append((f[0],f[1]))
print('airports with one off by over half its width and 15 m:',len(off),'; at least one moves at',sum(any(k in M for k in v) for v in off.values()),'; none at',sum(all(k in L for k in v) for v in off.values()))
far=[k for k in off if any(abs(float(dict(M).get(r,L.get(r))[6 if r in M else 3]))>30 for r in off[k])]
print('over 30 m:',len(far),'; at least one moves at',sum(any(k in M for k in off[a]) for a in far))
c=collections.Counter()
for v in off.values():
    if all(k in L for k in v): c[L[v[0]][2]]+=1
print('why at the others, by the first runway:',dict(c.most_common()))
print('moved with heights from the ground, to be read again:',sum(int(rw[k][13])&1 for k in M),'; length over 10% different:',sum(abs(float(f[8])-1)>.1 for f in M.values()))
s=json.load(open(D+'list.json')); print('sample',len(s),s[0])
big=[o for o in s if o[1]>=30]
moved=[o for o in big if (o[3],o[4]) in M]; print('gate 3: off by over 30 m in the sample',len(big),', moved',len(moved)); 
for o in big:
    if (o[3],o[4]) not in M: print('  stays',o[3],o[4],round(o[2]),L.get((o[3],o[4]),['','','?'])[2:])
print('72TA:',[L.get(k,M.get(k))[2] for k in rw if k[0]=='72TA'],any(k[0]=='72TA' for k in M))
for a in '1AA1 PHHF RPMG 65LA CYPC NTGY 12NC NTKK'.split(): print('gate 4',a,[('moved',M[k][6]) if k in M else L[k][2:] for k in rw if k[0]==a])
