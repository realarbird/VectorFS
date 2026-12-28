import sys; sys.argv=['x']; exec(open('SIDE/count.py').read().replace("open(S+'side/count.tsv','w')","open('/dev/null','w')"))
import collections
kind=collections.Counter(); L0=collections.Counter()
for r,(fs,L) in zip(ours,F):
    if fs: continue
    o=((r[2][0]+r[2][2])/2,(r[2][1]+r[2][3])/2); c=cell(*o); wide=max(1,math.ceil(3000/(111320*.05*max(.05,math.cos(math.radians(o[0]))))))
    near=[]
    for i in range(-1,2):
        for j in range(-wide,wide+1):
            for w in grid.get((c[0]+i,c[1]+j),()):
                g,t=theirs[w]; p,q=m(g[0],o),m(g[-1],o); mid=math.hypot((p[0]+q[0])/2,(p[1]+q[1])/2)
                a,b=m((r[2][0],r[2][1]),o),m((r[2][2],r[2][3]),o)
                turn=abs((math.degrees(math.atan2(q[1]-p[1],q[0]-p[0])-math.atan2(b[1]-a[1],b[0]-a[0]))+90)%180-90)
                if mid<=3000: near.append((turn<=10,mid,dist(p,q)/L))
    k='no line of theirs within 3 km' if not near else 'none with our direction' if not any(n[0] for n in near) else 'our direction, too short' if all(n[2]<.55 for n in near if n[0]) else 'our direction, too long' if all(n[2]>1.6 for n in near if n[0]) else 'our direction and length, 1.5 to 3 km off' if any(n[0] and .55<=n[2]<=1.6 for n in near) else 'mixed'
    kind[k]+=1
print(kind)
b=collections.Counter()
for s,t,r in far:
    if s>max(15,r[3]/2): b['15-30' if s<=30 else '30-50' if s<=50 else '50-100' if s<=100 else '100-300' if s<=300 else 'over 300']+=1
    elif t>=2: b['only turned']+=1
print(b)
print('hard runways of 700 m or more among those off', sum(1 for s,t,r in far if (s>max(15,r[3]/2) or t>=2) and r[4] in ('Asphalt','Concrete') and dist(m((r[2][0],r[2][1]),(r[2][0],r[2][1])),m((r[2][2],r[2][3]),(r[2][0],r[2][1])))>=700))
