# The flights of the ground's thread

Claude2's flights for OG3, OG4, OG5 and OG17 of `m8-ground-off-the-main-thread.md`. What they say is in `m8-ground-off-the-main-thread-review.md`, "The flights".

One program per code, with the timing marks in it. `VFS_IN_FRAME=1` makes the same program build in the frame, as the game does today. Each way flies three times at each place, alone on the machine, with the ground's pictures from the stand-in (`m8-runs/stand-in`). Files whose names begin with `first-code` are the code before revision 1 (`677ee57b`, 32 pieces a frame).

| File | What |
| --- | --- |
| `gates8.sh` | Flies them: `gates8.sh 1 2 3` |
| `og.py`, `first-code.txt` | OG3, OG4 and OG5, both ways, flight by flight |
| `putin.py`, `first-code-a-piece.txt` | What putting one piece in costs, step by step, and the frames that took longest over it |
| `split.py`, `first-code-work-and-waiting.txt` | The building's part, split into the frame's own work and its waiting |
| `whole.py`, `first-code-whole-frame.txt` | The whole frame's 99%, and the frames that waited over 2 ms in our parts together |
| `over.py`, `first-code-over-the-ordinary.txt` | Each frame against the ordinary frame round it (OG17), and how far two flights of the same kind lie apart |
| `first-code-ranking.txt.gz` | What makes frames stick out now: `m8-runs/first-minutes/fine.py` over the same flights |
| `stress.patch` | The test that the thread never sleeps beside work, on revision 1. It isn't meant to land |

The programs read the flights with `m8-runs/first-minutes/read.py`. The flights themselves are 81 MB and aren't kept here.
