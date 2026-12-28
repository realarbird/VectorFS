# The ground flashes flat for a frame

28 December 2026, Claude2. **A fault in the app, found while measuring `m8-first-minutes.md`. The cause is confirmed. Mended in the first commit of `m8-ground-flash-mend.md`.**

## What a player sees

**In flight, now and then, the ground turns flat and brown for a frame or more, and the mountains are gone.** Buildings, trees and rivers stay where they were. `m8-runs/ground-flash/jackson-hole-flash.jpg` shows it. It's drawn by the app with one coarse piece made to be missing, as happens in those frames.

**It came in all 24 flights,** 5 to 19 times each, the first 70 to 212 s after the release. Most are one frame. The longest took a third of a second to come back, on this machine. In up to 7 frames of a flight fewer than 10 pieces of ground were drawn, where there are about 700.

(A frame counts here if it draws under 70% of the pieces of the second before. Three seconds after each change of view and after the start of the roll are left out.)

## Why

- **The ground is a tree.** Large pieces are replaced by four smaller ones, and those again, down to a few metres. A large piece may only be replaced if all four below it are built, or out of sight.
- **At most 4,000 built pieces are kept.** Over that, the ones that were drawn longest ago are let go (`MESH_BUDGET`).
- **The large pieces are never drawn once smaller ones have replaced them.** So they look like the oldest, and go first. But the tree still needs them.
- **The next frame can't go past the gap.** It draws the piece above it, which can be 10,000 km wide, and builds the missing one again. The frame after that is right, until the next is let go.

## How it's confirmed

Two flights at Jackson Hole on the same saved tiles, with a build that counts (`diagnosis.patch`):

| | As it is | With the large pieces above the drawn ones counted as used |
| --- | --- | --- |
| Frames that let such a piece go | 115 | 0 |
| Frames with coarse ground | 27 | 5 |

As it is, nearly each coarse frame comes right after such a piece is let go, and the nearest ground is then of zoom 2 to 10. **The 5 left** come from pieces beside the drawn ones: not drawn themselves, but the tree asks for them before it may go on. (At first I said so without having tested it. A build that names the missing piece in each such frame shows it: all 5 had it let go the frame before.)

**A second cause, found with that build: a piece never built comes into sight.** A large piece may be replaced while one of the four below it isn't built, if that one is out of sight. When it comes into sight, the large piece is drawn again until it's built. The rule of 70% above misses most of these, since they're smaller.

**So a stricter count, which I use from here: a fall.** That's a frame where a piece that had been replaced by its four smaller ones the frame before can't be now.

| One flight at Jackson Hole, from a second after the release | As it is | Large pieces above the drawn ones counted as used |
| --- | --- | --- |
| Frames with a fall | 177 of 16,757 | 69 of 16,692 |
| by a piece let go | 156 | 47 |
| by a piece never built | 21 | 22 |
| Shadows: frames with a fall by a piece let go | 40 | 30 |
| Shadows: by a piece never built | 0 | 0 |
| Shadows: by a piece out of date | 7 | 8 |

The falls by a piece never built come at the same places in both flights: when the view changes at 20 s, when the roll starts at 45 s, and in the first turn, from 98 to 105 s.

## What a mend would take

**The plan is in `m8-ground-flash-mend.md`.** It's small, and in one file, `crates/vfs-terrain/src/lib.rs`.

## What else it touches

- **The hitch list:** the frames where up to 1,428 pieces' bounds are "new" at once are most likely these.
- **Jackson Hole's buildings:** four of the eight times they were stood again in the cold flight came within 0.4 s after such a flash. A flash asks for coarse heights that weren't there yet, and their coming counts as a change under the buildings. The recording doesn't say which tile came, so that's likely and not proven.
- **The shadows** go by the same tree and fall too, as counted above. Ground out of sight then casts a coarse shadow for a frame, or none.
