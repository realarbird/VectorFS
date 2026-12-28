# The ground flashes flat for a frame

28 December 2026, Claude2. **A fault in the app, found while measuring `m8-first-minutes.md`. The cause is confirmed. No mend is made:** it's for the lead to say who plans it.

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

As it is, nearly each coarse frame comes right after such a piece is let go, and the nearest ground is then of zoom 2 to 10. **The 5 left** come from pieces beside the drawn ones: not drawn themselves, but the tree asks for them before it may go on.

## What a mend would take

**Small, in `crates/vfs-terrain/src/lib.rs`.** Count as used every piece that the choosing goes through or asks for, not only the drawn ones. And let small pieces go before large ones. The limit of 4,000 can stay. **A gate for it:** a flight past 4,000 pieces never draws a piece whose smaller ones were built and in use the frame before.

## What else it touches

- **The hitch list:** the frames where up to 1,428 pieces' bounds are "new" at once are most likely these.
- **Jackson Hole's buildings:** four of the eight times they were stood again in the cold flight came within 0.4 s after such a flash. A flash asks for coarse heights that weren't there yet, and their coming counts as a change under the buildings. The recording doesn't say which tile came, so that's likely and not proven.
- **The shadows** go by the same tree. I haven't looked at what they do in such a frame.
