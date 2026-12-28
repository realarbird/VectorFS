import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read
for p in sys.argv[1:]:
    r = read.Run(p); rel = next(t for _, t, *x, n, w in r.all if "release" in n)
    F = [(t - rel, c, n) for ph, t, tot, f, c, n, w in r.all if t > rel + 1]
    skip = [t for t, _, n in F if "view" in n] + [45.0]
    names = [f"{w} fell, {x}" for w in ("camera", "shadows") for x in ("let go", "never built", "stale")]
    print(p.split("/")[-1], len(F), "frames; kept at most", int(max(c.get("pieces kept", 0) for _, c, _ in F)))
    for n in names:
        a = [t for t, c, _ in F if c.get(n, 0)]
        b = [t for t in a if not any(-0.1 < t - v < 3 for v in skip)]
        print(f"  {n}: {len(a)} frames, {len(b)} away from the jumps; first {a[0] if a else None}")
