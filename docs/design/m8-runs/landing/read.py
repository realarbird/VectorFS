#!/usr/bin/env python3
"""Reads the frames that the timing build wrote (docs/design/m8-first-minutes.md): the ordinary frame
and the frames that stick out of it, run by run. Python's standard library only. usage: read.py FILE..."""
import gzip, sys
from bisect import bisect_left
from collections import defaultdict

LIMIT, APART, WINDOW, BIN = 8.0, 0.5, 5.0, 0.5
# Parts that wait only for the window system or the graphics driver, which draws in software here.
DRIVER = ("events/rest", "handing in", "product ui", "the panel/its commands", "the panel/its levels",
          "recording/credits", "recording/tooltip", "recording/ui", "recording/other")


def frames(path):
    with (gzip.open if path.endswith(".gz") else open)(path, "rt") as f:
        for line in f:
            n, phase, t, parts, counts, notes = line.rstrip("\n").split("\t")
            p = {}
            for item in filter(None, parts.split(";")):
                name, v = item.rsplit("=", 1)
                w, c, gave, pushed = v.split("/")
                p[name] = (float(w), float(c), int(gave), int(pushed))
            yield phase, float(t), p, {k: float(v) for k, v in (i.split("=") for i in counts.split(";") if i)}, notes


def ours(parts):
    """Each part's (own time, waiting), without what isn't the app's: names with a "-", and the
    waiting for the driver (DRIVER). Waiting is the wall over the processor's time where the thread gave up."""
    out = {}
    for name, (w, c, gave, _) in parts.items():
        if not name.startswith("-"):
            out[name] = (c, max(0.0, w - c) if gave and name not in DRIVER else 0.0)
    return out


def middle(v):
    v = sorted(v)
    return v[len(v) // 2] if v else 0.0


class Run:
    def __init__(self, path):
        self.path, self.all = path, []
        for phase, t, parts, counts, notes in frames(path):
            fine = ours(parts)
            total = sum(a + b for a, b in fine.values())
            self.all.append((phase, t, total, fine, counts, notes, sum(p[0] for p in parts.values())))
        self.t = [f[1] for f in self.all]
        self.kept = {}

    def ordinary(self, i):
        """The middle length, and each part's middle, of the frames within 5 s in the same phase."""
        phase, t = self.all[i][:2]
        key = (phase, int(t / BIN))
        if key not in self.kept:
            at = (key[1] + 0.5) * BIN
            near = [f for f in self.all[bisect_left(self.t, at - WINDOW):bisect_left(self.t, at + WINDOW)] if f[0] == phase]
            names = {n for f in near for n in f[3]}
            self.kept[key] = (middle([f[2] for f in near]), {n: middle([sum(f[3].get(n, (0, 0))) for f in near]) for n in names})
        return self.kept[key]

    def hitches(self):
        open_, out = {}, []
        for i, (phase, t, total, fine, counts, notes, _) in enumerate(self.all):
            if phase == "before":
                continue
            usual, parts = self.ordinary(i)
            if total - usual <= LIMIT:
                continue
            over = defaultdict(float)
            for n, v in fine.items():
                over[n.split("/")[0]] += sum(v) - parts.get(n, 0.0)
            name = max(over, key=over.get)
            h = open_.get(name)
            if h is None or t - h["last"] >= APART or h["phase"] != phase:
                h = open_[name] = dict(name=name, phase=phase, first=t, frames=0, cost=0.0, worst=0.0, fine=defaultdict(float))
                out.append(h)
            h["last"], h["frames"], h["cost"] = t, h["frames"] + 1, h["cost"] + total - usual
            for n, v in fine.items():
                h["fine"][n] += sum(v) - parts.get(n, 0.0)
            if total - usual > h["worst"]:
                top = sorted(((sum(v) - parts.get(n, 0.0), n, v[1]) for n, v in fine.items()), reverse=True)[:4]
                h.update(worst=total - usual, length=total, at=t, top=[x for x in top if x[0] > 0.3], counts=counts, notes=notes)
        return out


def main():
    for path in sys.argv[1:]:
        run = Run(path)
        print(f"== {path.split('/')[-1]}: {len(run.all)} frames, to {run.t[-1]:.0f} s")
        off = [abs((b[1] - a[1]) * 1000 - b[6]) for a, b in zip(run.all, run.all[1:]) if a[1] >= 0 and a[0] != "before"]
        print(f"   FM2: the parts against the clock, worst {max(off):.2f} ms, over 0.3 ms: {sum(o > 0.3 for o in off)}")
        for phase in dict.fromkeys(f[0] for f in run.all):
            f = [x for x in run.all if x[0] == phase]
            v = sorted(x[2] for x in f)
            rate = len(f) / max(1e-9, f[-1][1] - f[0][1]) if len(f) > 1 and phase != "before" else 0
            print(f"   {phase:13} {len(f):6} frames {rate:5.1f}/s  middle {v[len(v)//2]:6.2f}  99% {v[int(len(v)*.99)]:6.2f}  worst {v[-1]:6.1f}  over 8 ms: {sum(x > LIMIT for x in v)}")
        for _, t, *_x, notes, _w in run.all:
            if notes:
                print(f"   {t:8.2f} {notes}")
        for h in run.hitches():
            top = ", ".join(f"{n} {o:.1f}" + (f" ({w:.1f} waiting)" if w > 0.3 else "") for o, n, w in h["top"])
            some = " ".join(f"{k} {v:g}" for k, v in h["counts"].items() if v and k != "nodes drawn")
            print(f"   {h['first']:7.2f} {h['phase']:13} {h['name']:17} x{h['frames']:<3} worst +{h['worst']:.1f} ({h['length']:.1f}) cost {h['cost']:.1f} | {top} | {some}" + (f" | {h['notes']}" if h["notes"] else ""))


if __name__ == "__main__":
    main()
