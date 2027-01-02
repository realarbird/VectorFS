# Code that waits for its gates

Copies of commits that live only in this machine's worktrees, so that a lost machine doesn't lose them. **None of it is on a branch as code.** What lands is made and reviewed on the lane's tip.

| Patch | On top of | What it waits for |
| --- | --- | --- |
| `1-compressed-pictures.patch` | `eb06bb21` on the lane | its gates, the lead's look at GP6, then the user's (`m8-ground-pictures.md`) |
| `2-limit-2.patch` | the first | its gates, together with the third (`m8-ground-pieces.md`) |
| `3-kept-bounds.patch` | the second | its gates (`m8-kept-bounds.md`) |
| `4-kit-off-the-main-thread.patch` | `b3fb6586` on the lane | its turn, then KP3 to KP5 (`m8-kit-off-the-main-thread.md`) |
