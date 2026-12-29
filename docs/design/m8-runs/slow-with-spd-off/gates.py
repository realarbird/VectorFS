"""gates.py: SO2, SO3, SO4, SO5 and SO12's two lines, read from law 3's long flights beside law 2's in the same case."""
import os,sys
F='WORK/'
def rd(f): return {tuple(c[:4]):c for c in (l.rstrip('\n').split('\t') for l in open(f)) if len(c)>16 and c[0]!='flaps'} if os.path.exists(f) else {}
def num(x):
    try: return float(x)
    except ValueError: return None
all_=[0]*5; stops={}
for load in ('251','121'):
    for kind in ('','-again','-same','-same-again'):
        n=load+kind; a=rd(F+'off/final/so2-%s.tsv'%n); b=rd(F+'swing/lane-law2-%s.tsv'%n)
        if not a: print(n,'not flown yet'); continue
        off=[k for k,c in a.items() if c[4]!='stays']; st=[k for k,c in a.items() if c[5]!='-']; gr=[k for k,c in a.items() if c[6]=='grows']; slow=min((float(c[11]),k) for k,c in a.items())
        for k,c in a.items(): stops[load,k[0]]=min(stops.get((load,k[0]),99),float(c[11]))
        print('%s kg%s: %d flights; SO2 let go %d, stray %d, grow %d; SO3 slowest %.1f %s'%(906+int(load),kind,len(a),len(off),len(st),len(gr),*slow))
        for k in off: print('   lets go:',k,a[k][4])
        up=[k for k in a if k[0]=='0' and k in b]
        if up:
            more=max((float(a[k][7])-float(b[k][7]),k) for k in up); low=max((float(b[k][14])-float(a[k][14]),k) for k in up if b[k][4]=='stays') if any(b[k][4]=='stays' for k in up) else None
            print('   SO4 flaps up, %d: most further off in bank than law 2 %+.2f %s; most lower at the end, ft %s'%(len(up),*more,low), '(told, not judged)' if load=='121' else '')
        so5=[k for k in a if k[1]=='full' or k[1]=='level' and kind=='-again' and k[2]=='level']
        if so5: worst=max((abs(float(a[k][14])-2000) if float(a[k][14])<4000 else abs(float(a[k][14])-8000),k) for k in so5); print('   SO5, %d: most off its altitude at the end, ft %.0f %s'%(len(so5),*worst))
        two=[k for k in a if k[1]=='two thirds']; late=[]; margin=[]
        if two and len(next(iter(a.values())))>19:
            for k in two:
                lit=a[k][17]; low=num(a[k][18]); at=num(lit.split(' s')[0]) if lit!='-' else None
                if low is None: continue
                if at is None or at>=low: late.append((k,lit,low))
                else: margin.append((low-at,k,lit))
            print('   SO12, %d at two thirds, %d of them 100 ft low: lit too late or not in %d %s; the closest %s'%(len(two),len(late)+len(margin),len(late),late[:3],min(margin) if margin else None))
            lit=[k for k in so5 if a[k][17]!='-']; print("   SO12, SO5's flights with the sign lit: %d of %d %s"%(len(lit),len(so5),[(k,a[k][17],a[k][19]) for k in lit[:6]]))
print('slowest by weight and flaps:',{('%d kg'%(906+int(l)),s):v for (l,s),v in sorted(stops.items())})
