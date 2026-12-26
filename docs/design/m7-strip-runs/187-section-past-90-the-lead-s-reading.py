# What TN 3361's section past 90 degrees would add to our wing's yaw in a steady turn, by hand:
# each strip in its own local wind, no induced velocity, wing only, about the CG's axis.
import re, sys
from math import sin, cos, atan2, radians as R, degrees as D
src = open(sys.argv[1]).read()
i = src.index('= [', src.index('const NACA_2412: [')); block = src[i:src.index('\n];', i)]
rows = [tuple(float(x) for x in m) for m in re.findall(r'\[(-?[\d.]+), (-?[\d.e-]+), (-?[\d.e-]+), (-?[\d.e-]+)\]', block)]
def lin(t, x, k):
    for a, b in zip(t, t[1:]):
        if a[0] <= x <= b[0]: return a[k] + (b[k] - a[k]) * (x - a[0]) / (b[0] - a[0])
    raise ValueError(x)
# alpha, cl, cd past 90: the lead's blind reading (m7-tn3361-second-read.tsv at 1394b01f; a place it leaves
# empty is filled along its own column), and my own second one. My first is dropped, by the lead's word.
LEAD_CL = [(90,.085),(96,-.11),(100,-.25),(104,-.35),(108,-.475),(110,-.54),(112,-.58),(116,-.68),(120,-.775),(124,-.86),(128,-.92),(130,-.965),(132,-.99),(136,-1.02),(140,-1.055),(146,-1.04),(150,-.935),(155,-.77),(156,-.735),(160,-.69),(162,-.685),(166,-.765),(170,-.765),(172,-.775),(174,-.64),(176,-.44),(178,-.245),(180,0)]
LEAD_CD = [(90,2.06),(96,2.05),(100,2.02),(104,1.95),(108,1.90),(110,1.86),(112,1.82),(116,1.755),(120,1.69),(124,1.575),(128,1.485),(130,1.41),(132,1.34),(136,1.21),(140,1.09),(146,.865),(150,.675),(156,.44),(160,.33),(166,.265),(170,.155),(174,.06),(176,.035),(180,.01)]
LEAD = [(x, lin(LEAD_CL, x, 1), lin(LEAD_CD, x, 1)) for x, _ in LEAD_CL]
MINE = [(90,.086,2.055),(100,-.248,2.02),(110,-.53,1.855),(120,-.77,1.685),(130,-.96,1.41),(140,-1.072,1.10),(150,-.93,.69),(160,-.688,.344),(170,-.778,.162),(180,0,.02)]
def chord_force(x, past):
    if past and x > 90: cl, cd = lin(past, x, 1), lin(past, x, 2)
    else: cl, cd = lin(rows, x, 1), lin(rows, x, 2)
    a = R(x); return cd * cos(a) - cl * sin(a)       # aft, along the chord
def yaw(alpha, w, past, b=11.0, n=400):
    # A turn to the right about the wind: p = w cos a, r = w sin a, in units of 2V/b.
    s = 0.0; seen = 0
    for j in range(n):
        y = -1 + (j + .5) * 2 / n
        u, v = cos(R(alpha)) - w * sin(R(alpha)) * y, sin(R(alpha)) + w * cos(R(alpha)) * y
        x = D(atan2(v, u))
        if x > 90: seen += 1
        if x < -180 or x > 180: continue
        s += y / 2 * chord_force(x, past) * (u * u + v * v) / n   # N / (q S b)
    return s, seen / n
print('chord force past 90:', ' '.join(f'{x}: ours {chord_force(x,None):+.2f} lead {chord_force(x,LEAD):+.2f} mine {chord_force(x,MINE):+.2f};' for x in range(90,180,10)))
print('alpha  rate   ours    change lead   mine     share of the span past 90')
for alpha in (55, 60, 70, 80, 90):
    for w in (.45, .65, .9, 2, 3.3, 5):
        o, share = yaw(alpha, w, None)
        print(f'{alpha:4} {w:5} {o:+.4f}  {yaw(alpha,w,LEAD)[0]-o:+.4f} {yaw(alpha,w,MINE)[0]-o:+.4f}  {100*share:.0f}%')
