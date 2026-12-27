# What the propeller's side force and its wash over the body take from C_n per degree of sideslip, by hand sums
# (docs/design/m7-power-on-the-body.md). C_n per degree x 10,000 throughout.
from math import sqrt, pi, cos, degrees
S, B = 16.25, 11.20                       # TN D-7149, page 4
PX = 1199 / 8.61                          # pixels a meter on figure 2(a) at 300 dpi
D, ARM = (373 - 85) / PX, (386 - 95) / PX # the propeller's diameter, and how far ahead of the moment center
CY0 = 0.094                               # Report 819, figure 5, two blades at 20 degrees, no thrust
BOX = 1.25                                # a rounded box over an ellipse, Estimated
# Figure 2(a)'s side view: x, the top and the bottom, pixels. The wing's root is part of the side.
SIDE = [(105,203,248),(115,199,265),(125,196,285),(140,191,300),(160,187,311),(185,181,318),(215,177,320),
        (250,173,321),(273,170,321),(300,155,321),(330,138,321),(355,125,321),(360,97,321),(400,94,321),
        (440,93,320),(485,96,317),(530,102,313),(590,133,305),(640,140,298),(690,152,289),(743,168,279),
        (800,169,269),(900,170,250),(1000,171,232),(1100,172,214),(1145,173,206),(1158,175,180)]
ALPHA = (0, 4, 8, 12, 16, 18)
OFF, ON = (-6, -6, -4, -2, 1, 2), (-11.2, -10.8, -9.1, -7.1, -4.2, -1.1)

def inflow(tqs, s=S, d=D):
    tc = tqs * s / (2 * d * d)
    return (sqrt(1 + 8 * tc / pi) - 1) / 2
def f(a): w = (1 + 2 * a) ** 2; return (1 + a) * ((1 + a) + w) / (1 + w)
def turn(a):
    w = 1 + 2 * a
    return 2 * a * w / (1 + w * w) + 0.02 * (a > 0)
def propeller(tqs, s=S, b=B, d=D, arm=ARM):
    return -1e4 / (180 / pi) * CY0 * f(inflow(tqs, s, d)) * (pi / 4 * d * d / s) * arm / b
def factor(x, tqs):
    "The push on a slice x meters behind the propeller, over the push with no thrust."
    a = inflow(tqs); grown = (1 + x / sqrt(x * x + D * D / 4)) / 2
    along = 1 + 2 * a * grown
    across = 1 + ((1 + 2 * a) * (1 - turn(a)) - 1) * grown
    return along * across
def slices():
    rows = [((x - 95) / PX, (386 - x) / PX, BOX * pi / 4 * ((b - t) / PX) ** 2, (b - t) / PX) for x, t, b in SIDE]
    # The nose's own area is there from the spinner's tip, 43 pixels ahead of the propeller.
    rows = [(0.0, (386 - 95) / PX, 0.0, 0.0)] + rows
    return [((p[0] + q[0]) / 2, (p[1] + q[1]) / 2, q[2] - p[2], (p[3] + q[3]) / 2 * (q[0] - p[0])) for p, q in zip(rows, rows[1:])]
def body(tqs, part):
    top = max(range(len(slices())), key=lambda i: sum(r[2] for r in slices()[:i + 1]))
    rows = slices()[:top + 1] if part == 'front' else slices()[top + 1:]
    return -1e4 / (180 / pi) * sum(2 * da * arm * factor(x, tqs) for x, arm, da, _ in rows) / (S * B)

print(f'propeller {D:.2f} m across, {ARM:.2f} m ahead; the side is {sum(r[3] for r in slices()):.1f} m2')
for t in (0, .14, .30): a = inflow(t); print(f'T/qS {t:.2f}: a {a:.3f}, the wash {1+2*a:.2f} V, f(a) {f(a):.2f}, 1-A {1-turn(a):.2f}, a push far back {(1+2*a)**2*(1-turn(a)):.2f} times')
prop = propeller(.30) - propeller(0)
print(f'the propeller: {propeller(0):+.2f} with no thrust, {propeller(.30):+.2f} at 0.30, the change {prop:+.2f}')
front, rear = [(body(0, p), body(.30, p)) for p in ('front', 'rear')]
print(f'the body by the theory: front {front[0]:+.2f} to {front[1]:+.2f}, rear {rear[0]:+.2f} to {rear[1]:+.2f} (all of it {front[0]+rear[0]:+.1f}, where -6 is measured)')
fr, rr = front[1] / front[0] - 1, rear[1] / rear[0] - 1
print(f'the wash adds {100*fr:.0f}% to the front and {100*rr:.0f}% to the rear')
print('alpha  measured  propeller  front alone: body, sum, share   all of it: body, sum, share')
within = part = 0
for al, off, on in zip(ALPHA, OFF, ON):
    loss = on - off; one = fr * front[0]; both = one + rr * (off - front[0])
    s1, s2 = prop + one, prop + both
    lo, hi = sorted((s1, s2))
    within += lo - 1 <= loss <= hi + 1; part += max(s1 / loss, s2 / loss) >= .25
    print(f'{al:4} {loss:+9.1f} {prop:+9.2f} {one:+15.2f} {s1:+6.2f} {100*s1/loss:5.0f}% {both:+18.2f} {s2:+6.2f} {100*s2/loss:5.0f}%')
print(f'within the range, to 1, at {within} of 6; a quarter or more at {part} of 6')
print('with a blade 0.06 or 0.08 of the diameter wide, the propeller\'s change is', ' and '.join(f'{prop*w/.072:+.2f}' for w in (.06, .08)))
for box in (1.0, 1.5): print(f'with the section\'s factor {box} the front alone is {fr*front[0]*box/BOX:+.2f}')

print('\n44a, ours at 45 kt and alpha 16: C_n 9.8, sideslip 7.9 at 2.5 s, flown 27')
# The spin entries' copy: aircraft.rs's inertia with 72 kg of fuel, and its CG at the wing's quarter chord.
# The first run had 1.80 and 2700 here, typed without looking them up.
s0, b0, d0, arm0, izz, q = 16.17, 11.0, 1.93, 1.745, 2999.4, 0.5 * 1.225 * (45 * 1852 / 3600) ** 2
def swing(c, t=2.5):
    w2 = q * s0 * b0 * c * 1e-4 * 180 / pi / izz
    return (1 - cos(sqrt(w2) * t)) / w2 if w2 > 0 else t * t / 2
def ours(tqs, part):
    p = propeller(tqs, s0, b0, d0, arm0) - propeller(0, s0, b0, d0, arm0)
    fb = body(tqs, 'front') / front[0] - 1; rb = body(tqs, 'rear') / rear[0] - 1
    base = OFF[4]
    b = .86 * (fb * front[0] + (rb * (base - front[0]) if part == 'all' else 0))
    return p, b
for t in (.31, .38, .41):
    for part in ('front', 'all'):
        p, b = ours(t, part); c = 9.8 + p + b
        print(f'T/qS {t}: propeller {p:+.2f}, the body, {part}: {b:+.2f}; C_n {c:.1f}; sideslip {7.9*swing(c)/swing(9.8):.1f}')
print(f'with the measured loss whole, 5.2: C_n 4.6; sideslip {7.9*swing(4.6)/swing(9.8):.1f}; with no C_n at all {7.9*swing(1e-6)/swing(9.8):.1f}')
