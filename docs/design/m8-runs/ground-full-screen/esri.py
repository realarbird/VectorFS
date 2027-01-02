#!/usr/bin/env python3
"""How many of the ground's pictures each recorded flight loaded, and how many of them for the first time. usage: esri.py FILE..."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import read
tot = first = 0
for path in sys.argv[1:]:
    try: r = read.Run(path)
    except Exception as e: print(path.split("/")[-1], "not read:", str(e)[:60]); continue
    n = sum(f[4].get("pictures", 0) for f in r.all); a = sum(f[4].get("pictures first asked for", 0) for f in r.all)
    tot += n; first += a
    print(f"{path.split('/')[-1][:-7]:24} {n:8.0f} loaded {a:7.0f} first asked for; {len(r.all)} frames")
print("sum", int(tot), int(first))
