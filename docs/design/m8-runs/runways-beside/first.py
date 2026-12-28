"""Rule 1, and which of the runways off to the side the first step may look at: hard and 700 m or longer."""
import csv,json,math,collections
W='WORK/'
US={"US","PR","VI","GU","AS","MP","UM","MH","FM","PW"}; SIX={"KBOS","KJFK","KLAX","EGLL","RJTT","KJAC"}
pub=collections.defaultdict(list)
for b in csv.DictReader(open(W+'src/nasr_APT/APT_BASE.csv',encoding='latin-1')):
    if b['FACILITY_USE_CODE']=='PU':
        p=(float(b['LAT_DECIMAL']),float(b['LONG_DECIMAL']))
        for c in {b['ARPT_ID'],b['ICAO_ID']}-{''}: pub[c].append(p)
air={}
for l in open(W+'airports.tsv'):
    f=l.rstrip('\n').split('\t'); air[f[0]]=f
def public(k):
    f=air[k]; la,lo=int(f[9])/1e7,int(f[10])/1e7
    if f[7] not in US: return False
    return any(math.hypot(p[0]-la,(p[1]-lo)*math.cos(math.radians(la)))<.1 for c in f[:5] if c for p in pub.get(c,[]))
rw={}
for l in open(W+'table.tsv'):
    f=l.rstrip('\n').split('\t'); rw[f[0],f[1]]=f
why=collections.Counter(); out=[]; allpub=sum(public(k) for k in air if k in {x[0] for x in rw})
for l in open(W+'side/count.tsv'):
    k,n,w,far,side,turn,share,way=l.rstrip('\n').split('\t')
    if w!='off to the side': continue
    f=rw[k,n]; a=[int(x)/1e7 for x in f[2:6]]; L=math.hypot((a[2]-a[0])*111132,(a[3]-a[1])*111320*math.cos(math.radians(a[0])))
    r='one of the six' if k in SIX else 'public, by the FAA' if public(k) else 'not hard' if f[11] not in ('Asphalt','Concrete') else 'under 700 m' if L<700 else 'to be looked at'
    why[r]+=1
    if r=='to be looked at': out.append([k,n,*a,int(f[8])/10,float(side),float(turn),way])
print(allpub,'public airports in the table'); print(why, len({o[0] for o in out}),'airports'); json.dump(out,open(W+'side/first.json','w'))
P={k for k in {x[0] for x in rw} if public(k)}; us=[k for k in {x[0] for x in rw} if air[k][7] in US]
print('US airports',len(us),'public',len(P),'runways at public ones',sum(k in P for k,_ in rw))
no=[k for k in us if k not in P]; codes=sum(any(c in pub for c in air[k][:5] if c) for k in no); print('not public but a public code matches elsewhere',codes,[ (k,air[k][:7]) for k in no if any(c in pub for c in air[k][:5] if c)][:4])
