# The timing of the first three minutes

What `docs/design/m8-first-minutes.md` was measured with. **None of it goes into the app.**

- `timing.patch`, on `86ea8206`: the timing build that flew. `vello.patch` goes on vello 0.11.0, copied to `../wt-hitch-vello` beside the worktree.
- `timing-with-counts.patch`: the same, with the count of the ground pieces' bounds. Use it in place of `timing.patch`, not on top.
- `run.sh`, `all.sh`, `all2.sh`: the flights. The paths in them are those of the machine they ran on.
- `read.py`: one run, hitch by hitch. `rank.py`: the ranked list. `parts.py`: each part's mean over a stretch.
- **Each cold flight fetches the map's tiles through the app's own client.** Read the rule on that in `docs/cloud/COORDINATION.md` before flying any again.
- `fine.py`: the list by the finest part. `fm4.py`: which warm hitches come again. Their output and `rank.py`'s: `fine.txt`, `fm4.txt`, `rank.txt`. `every-hitch.txt.gz` is `read.py` over all 24 flights.
- `bounds.txt`: the counting build's flight, read.
- `layout-cost.patch`, on top of `timing.patch`: what a layout's coming costs, step by step, and the ground's pieces under it. Output: `layout-cost.txt`. It reads map tiles from a folder that already holds them.
