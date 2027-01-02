# Code that waits for its gates

**Four commits are on Claude2's branch to be read, and don't land yet** (2 January 2027, 07:20 UTC). Who merges the branch before then gets them too.

| Commit | What | What it waits for |
| --- | --- | --- |
| `69101f57` | the ground's pictures compressed, four times those in use kept | the user's look at the before and after page (`m8-ground-pictures.md`) |
| `62313bd7` | the limit on kept pieces follows the window | GP2 as worded at all five sizes (`m8-ground-pieces.md`) |
| `055359a3` | the ground's bounds kept from frame to frame | KB4 (`m8-kept-bounds.md`) |
| `f7fb6e4b` | a test for the kept bounds, no other code | goes with them |

One more is here as a patch, so that a lost machine doesn't lose it:

| Patch | On top of | What it waits for |
| --- | --- | --- |
| `4-kit-off-the-main-thread.patch` | `b3fb6586` on the lane | its turn, then KP3 to KP5 (`m8-kit-off-the-main-thread.md`) |
