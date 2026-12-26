import collections
src=open('/tmp/claude-0/s/624733534552/scratchpad/py/pairs.py').read().split("T=collections.Counter()")[0]
exec(src)
T=collections.Counter(); ex=[]
for (n,x,y,d),here in B.items():
    if d!='Near': continue
    for k,b in here.items():
        o=own(b['R']); c='own<=1' if o<=1 else 'own>1'; dr='undrawn' if b['look']=='undrawn' else 'drawn'
        T[c,dr,'airport' if b['found']!='-' else 'plain']+=1
        if (c=='own<=1' and dr=='drawn') or (c=='own>1' and dr=='undrawn' and b['found']!='-'): ex.append((n,x,y,k,round(o,2),b['found'],b['look'][:60]))
for k in sorted(T): print(*k,T[k])
for e in ex[:12]: print(e)
for k in ((1,58),(1,86)):
    b=B[('EDDF',8582,5552,'Near')][k]; ys=[q[1] for q in b['R'][0]]; print(k,b['h'],b['found'],'y',min(ys),max(ys))
b=B[('EDDF',8582,5553,'Near')][(2,19)]; print((2,19),b['h'],min(q[1] for q in b['R'][0]),max(q[1] for q in b['R'][0]))
print('--')
for e in ex:
    if e[5]!='-': print(e)
