"""note.py LOAD: the note's tables from the rows, first set, fair set and the two at one throttle."""
import os, sys
D=os.path.dirname(os.path.abspath(__file__))+'/'; load=sys.argv[1]
def read(n): return {tuple(c[:4]):c for c in (l.split('\t') for l in open(D+n).read().split('\n')[1:]) if len(c)>16}
off=lambda c:c[4]!='stays'
at=lambda c:float(c[4].split(' at ')[1].split(' s,')[0])
fault=lambda c:c[5]!='-' or c[6]=='grows'
def most(r):
    late=[c for c in r if not off(c) or at(c)>60]
    return '%.1f'%max(float(c[7]) for c in late) if late else 'let go before the second minute'
def pair(a,b): return a+', both' if a==b and a.startswith('let') else (('law 2 '+a) if a.startswith('let') else a)+' / '+b
def span(v,f='%d'): 
    v=[f%x for x in v]; return v[0] if v[0]==v[-1] else v[0]+'-'+v[-1]
def when(r): v=sorted(at(c) for c in r if off(c)); return span(v) if v else 'none'
def feet(r):
    v=sorted(int(c[14]) for c in r); lo=[x for x in v if x<v[-1]-500]; hi=[x for x in v if x>=v[-1]-500]
    t=lambda x:f'{x:,}'.replace('-','−'); s=t(hi[0])+('-'+t(hi[-1]) if hi[0]!=hi[-1] else ''); return s+(' and '+', '.join(map(t,lo)) if lo else '')
NAME={'0':'Up','1':'1st stop','2':'2nd stop','3':'Full'}
def compare(two,main,words):
    k=list(two); print(words,': lets go',sum(off(two[x]) for x in k),'/',sum(off(main[x]) for x in k),'of',len(k))
    w=[x for x in k if off(two[x]) and not off(main[x])]; s=[x for x in k if not off(main[x]) and not off(two[x]) and fault(two[x]) and not fault(main[x])]
    o=[x for x in k if off(main[x]) and not off(two[x])]
    print('   worse: lets go where main stays',len(w),sorted({(x[0],x[1],x[2]) for x in w}),'| faulty where main is fine, both on',len(s),s,'| law 2 on where main lets go',len(o),'of them up',sum(x[0]=='0' for x in o),'straying',[(x,two[x][7]) for x in o if fault(two[x])])
def throttles(two,main,stops,both):
    for s in stops:
        for p in ('shut','two thirds','level','full'):
            c=lambda d,b:[v for k,v in d.items() if k[0]==s and k[1]==p and k[2]==b]
            r=[c(d,b) for b in ('level','turning') for d in (two,main)]
            def cell(a,b): 
                n=f'{sum(map(off,a))} / {sum(map(off,b))}'
                if not both or not (any(map(off,a)) or any(map(off,b))): return n
                return n+(f', {when(a)} / {when(b)} s' if any(map(off,a)) and any(map(off,b)) else f', main {when(b)} s' if any(map(off,b)) else f', law 2 {when(a)} s')
            m=[r[0],r[1]]  # wings level only
            print(f'| {NAME[s] if p=="shut" else ""} | {p if p!="level" else "level"+chr(39)+"s"} | {cell(r[0],r[1])} | {cell(r[2],r[3])} | {pair(most(m[0]),most(m[1]))} |')
def shares(two,main):
    for s in '123':
        for p in ('0.95','0.90','0.85','0.80'):
            a,b=[[v for k,v in d.items() if k[:2]==(s,p)] for d in (two,main)]
            print(f'| {NAME[s].split()[0]+", " if p=="0.95" else ""}{int(float(p)*100+.5)}% | {sum(map(off,a))} / {sum(map(off,b))} | {when(a)} / {when(b)} | {pair(most(a),most(b))} | {feet(a)} / {feet(b)} |')
a,b=read(f'lane-law2-{load}.tsv'),read(f'main-law1-{load}.tsv'); compare(a,b,'first'); throttles(a,b,'0123',False)
a,b=read(f'lane-law2-{load}-again.tsv'),read(f'main-law1-{load}-again.tsv'); compare(a,b,'fair'); throttles(a,b,'123',True)
for w in ('same','same-again'): a,b=read(f'lane-law2-{load}-{w}.tsv'),read(f'main-law1-{load}-{w}.tsv'); compare(a,b,w); shares(a,b)
