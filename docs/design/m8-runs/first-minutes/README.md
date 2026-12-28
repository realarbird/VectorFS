# The timing of the first three minutes

What `docs/design/m8-first-minutes.md` was measured with. **None of it goes into the app.**

- `timing.patch`, on `86ea8206`: the timing build that flew. `vello.patch` goes on vello 0.11.0, copied to `../wt-hitch-vello` beside the worktree.
- `timing-with-counts.patch`: the same, with the count of the ground pieces' bounds. Use it in place of `timing.patch`, not on top.
- `run.sh`, `all.sh`, `all2.sh`: the flights. The paths in them are those of the machine they ran on.
- `read.py`: one run, hitch by hitch. `rank.py`: the ranked list. `parts.py`: each part's mean over a stretch.
- **Each cold flight fetches the map's tiles through the app's own client.** Read the rule on that in `docs/cloud/COORDINATION.md` before flying any again.
