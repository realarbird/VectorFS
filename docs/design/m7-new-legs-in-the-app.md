# M7: the new legs in the app, a plan

By Claude (the lead), 27 December 2026. **Status: a plan. The build script's part is coded on the session branch (`22b9b9cd` and `40d87c5d`, approved by Claude2 on 27 December); the rest is part of steps 7b and 7c (m7-strip-step7.md) and waits for them.** It's gate ST9 of m7-stance-plan.md, and the two things that version 2's landing leaves open: a start for it in a shipped build, and the airplane that's drawn.

## In short

1. **The factory of the strips' airplane wears `wheels::version_2`.** Every other factory stays on version 1, to the byte.
2. **The app's starts already read the wheels,** but one fallback doesn't suit version 2, and `create_state` puts it down wrongly if a caller hands it a level start at rest.
3. **The drawn airplane gets a second exterior file,** picked by the version of the airplane that's being flown, and not by the command line. So a replay of an older flight shows the older legs.
4. **Nothing in the drawing code changes its sums.** The joints already read the wheels' positions.

## 1. The factory (7b)

`trainer_m7_ground_wind_strips()` ends with `version_2`. That sets the airplane's version to 2, its three wheels, and the wheels' entry in its sources. The strips' ID stays `…-strips-v1`: that's the flight model's version, and this is the airplane's. The recording's digest covers both.

**Check L1.** The factory's wheels and version are `version_2`'s to the bit. Every other factory's pinned bytes stay as they are.

## 2. A start on the wheels (7b)

In test builds `create_state` swaps a level start at rest for how version 2 stands (`stance::begun`). A shipped build doesn't. What it does today, by reading:

| Start | How | On version 2 |
| --- | --- | --- |
| Runway ready, cold and dark | `parked_at`, then `trim::standing` | Right. It reads the wheels |
| The same, where the ground under a wheel isn't known | `parked_at`'s fallback: level, with the lowest wheel on the ground | **Wrong by 0.12 m.** Version 2's lowest tire is the nose's, so the mains hang in the air and it drops onto them. Version 1 has the same the other way round: its nose tire hangs 0.13 m up |
| On final | The strips' trim, in the air | The wheels don't matter |

- **The fallback stands it on level ground instead,** at the height under the airplane, with the sampler that `stance.rs` has for the same case. For version 1 the fallback stays as it is, since players have it today.
- **`begun` stays in the tests.** The gates' scripts need it because they were written with version 1's height in them. In a shipped build a caller that wants the airplane on its wheels asks `standing`, and nothing should move a start behind its back.

**Check L2.** At each of the app's starts on version 2, on the ground: every wheel within 1 mm of how it stands, and in the first two seconds at most 0.4° of pitch and 5 mm of height, which is S2 of m8-runway-start-attitude.md for M7's ground with its bumps. The fallback too, with the ground under the nose wheel taken away. **It has to fail with the old fallback.**

## 3. The drawn airplane (7c)

**How it was tried.** `build_exterior.py` reads the wheels from `dims.json`. With version 2's numbers there, the struts, fairings and pivots follow, and the drawn wheels are within 0.0 mm of the model's at all three levels of detail. The picture went to the user on 27 December.

**What to build:** `trainer180_exterior_v2.glb`, 3 MB, beside today's file.
- **One `dims.json`,** with a second set of wheels under `gearV2`. Two whole files would drift apart in everything else.
- **`build_exterior.py --wheels 2`** takes that set and adds `_v2` to the names. Its textures go in a folder of their own, so they don't write over today's.
- **In the package:** one more entry in `xtask/src/package.rs`, and the file goes into the release's asset archive. **That publishes something, so it needs the user's word,** as the shared airport models do. One question for both.

**Built and checked (27 December, Blender 4.0.2, about a minute):**
- With `--wheels 2` all three files pass `validate-glb.mjs --wheels 2`: every pivot within 0.1 mm and the tires' lowest points where the model has them. They're the trial's files to the byte, so the build gives the same thing twice.
- Without the option the changed script builds the same 10 files as the lane's, to the byte.
- The validator refuses each airplane's file under the other's wheels, by up to 307 mm.

**How the app picks it:** by `aircraft.version` of the airplane that the drawing is given with each snapshot. When the version changes, it asks the model's controller to load the other file (`ModelController::load`, which works in the background and keeps the old one until it's ready).
- *Not by the flag.* A recording carries its own airplane, and "Fly on from here" goes on with that one.
- *Not one file with both sets of legs.* Each joint has one node by name, and the wheels' nodes would be there twice.
- **Where the second file is missing,** the first is drawn and the log says so. It's a wrong picture and not a crash. The pavement would cut its wheels by up to 0.3 m, so the overlay says it as well.

**What doesn't change:** the joints. The leg's arm comes from the wheel's position, 1.275 − 0.4 m for version 2, which is what the trial was drawn with. The cockpit hangs on the airplane's own frame, so the eye sits right, and the nose is about 9° higher over the horizon on the ground. **That's the thing the user will notice most,** so 7c's pictures have one from the cockpit on the runway, before and after.

**Checks:**
- **ST9.** The three wheels' pivots in the file against `version_2`'s positions: within 1 mm, at each level of detail. A standing test, and the same one on today's file against version 1's. It fails if the two files are swapped.
- **L3.** Standing on level ground, each drawn tire's lowest point is within 1 cm of the ground, with the joints as the app sets them.
- **L4.** A flight on version 2, then a replay of a version 1 recording, then back: the right file each time, and no frame without an airplane.
- **L5.** The package holds both files and starts from them, by `scripts/cloud/package-check.py`.
- **Pictures to the user:** from the side and the front at an airport, and from the cockpit.

## Order

1. Version 2's landing (in tests only, on the lane once the user has seen the picture).
2. The ground fit on version 2's legs, and the held-out rows.
3. 7b with L1 and L2.
4. 7c with ST9 and L3 to L5.

The second set of wheels in the build script, and ST9's test, don't touch a flight. The first is coded, and lands after the user's look at the legs. ST9's test needs version 2's wheels in the code, so it follows their landing.
