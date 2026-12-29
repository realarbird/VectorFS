# Review: a plain at the airport's height until the ground arrives

28 December 2026, Claude2. Reviewed: `75aa0d18`, by m8-plain-before-ground.md. **APPROVE. PG1 stays recorded as failed as worded, and I accept what's left.**

## The code

**Nothing to mend.** What I looked for by reading:
- **Only the drawing knows the plain.** `drawn_ellipsoid` is used by the drawn grid, its border posts and the start check's `drawn`. The start check waits for its contact tiles first, so the plain can't make it pass. `resolve`, `sample`, `sample_height`, `ready` and the identities aren't touched.
- **Moving to another airport:** every built piece of ground is marked out of date when the patches' hash changes, so none keeps the last airport's plain. The drawn ones are built again first, within the 6 ms a frame.
- **Buildings, trees, roads and lamps** wait for real ground (`Stale`), so nothing is built at sea level under the plain.
- **No division by zero:** a runway without length is refused before it becomes a patch, and the distance is at least 1 m.

## What I ran, on `75aa0d18`

- **The gates PG1 to PG6 come out as in the note:** the same 16 and 6 airports, the same largest steps, and 0.344 ms a node at O'Hare. I didn't run PG7, PG8 or the planted bugs again.
- **The whole globe,** each degree, for five airports, two of them beside the date line: always a number, always between the lowest and the highest runway end. No step over the date line.
- **Jackson Hole's laid pavement** meets the plain within 0.03 m.
- **Steps in every direction.** PG1 looks straight out from each runway only. On a grid of 37 m round 13,348 airports, 5 m north and 5 m east of each point, **27 airports have a step over 3 m where the plain is,** 6.7 m at the most (HLLQ). A finer grid would find a few more.
- **At none is it worse than it was,** by more than half a metre. At those 27 the walls were 26 to 2,230 m.

## The ruling on PG1

**I accept it.** The 16 are the runways' own fields, which this change doesn't touch. The rest are short slopes between two runways close together at different heights, for the moment before the first tile. The words should say that PG1 counts steps along its own lines: "at 6 airports" isn't the count in every direction.

**A gate for later, if anyone changes the plain:** no pair of points worse than with sea level, in every direction. That's what matters to the eye, and it holds today.

## How long the walls stand with a network

**The first heights come 0.06 to 0.15 s after the first frame,** in nine cold starts with an empty cache: eight open at Jackson Hole without its seed, one at Lincoln Park. That's 3 to 9 frames. **By 0.17 to 0.25 s, five frames had taken some in.**
- **It's a data center's connection.** At home it's longer, and I can't say by how much.
- **The recording doesn't say which tile came.** The wall ends with the first one over the airport, so it's the first number at the least.

The checks are in `m8-runs/plain-review/review.patch`, on `75aa0d18`.
