# M7: how the airplane stands on its wheels

By Claude2, 25 December 2026, asked for by the lead. **Status: a finding. The real airplane's side is read; ours is measured for all three of its versions, the players' among them. The gear isn't changed: the ground fits rest on it.**

**In short:** a real 172 stands about 5° nose-up. Ours stands about 4° nose-down, so it's about 9° out, and the wrong way.

## The real one

Two of Cessna's handbooks, Section 1 only. Neither drawing is in this repository.

| Source | What it shows | Nose-up |
| --- | --- | --- |
| Reims/Cessna F172N, August 1976, Figure 1-1, page 1.2 | The fuselage is drawn level, with a line under the wheels that rises toward the tail. The angle is printed | **5°** |
| The same, measured | The line under the wheels against the level line; against the propeller | 3.3°; 4.1° |
| 172S Nav III, Figure 1-1, page 1-4, "Normal Ground Attitude" | Drawn standing on the ground, "with nose strut showing approximately 2\" of strut". The propeller leans back, and the window's sill slopes down to the tail | 6.8°; 6.8° |
| The same, less the 0.6° by which its nose wheel is drawn off the ground | | 6.2° |

- **The printed number is the best one here.** The first drawing doesn't measure its own 5°, so neither is to scale to better than a degree or two. Both say nose-up, by 3 to 7°.
- **It changes with load and with the nose strut's pressure.** Neither handbook gives a range.
- **"Level" is the fuselage's reference,** which our body axis follows: our wing's root is set 1.5° above it, as the 172's is said to be (m7-wing-twist.md).

## Ours

- **The cause is in the gear's three positions.** The mains' tires reach 1.38 m below the datum and the nose's 1.25 m, 1.65 m apart. That's 4.5° nose-down before any strut moves. For 5° nose-up the nose wheel would have to reach about 0.14 m lower than the mains, not 0.13 m higher. They're the legacy trainer's numbers, marked "Estimated" there.
- **The released combination stands at −3.95° at full fuel and −4.09° light** (run 189).
- **All three versions stand alike** (run 193, at `ac169e5e`). I'd predicted the first two within 0.3° of the third, since they have the same three positions, and they are:

| | Full fuel | Light |
| --- | --- | --- |
| **The legacy trainer, which players fly today** | **−3.88°** | **−4.03°** |
| Ground and wind | −3.95° | −4.09° |
| Released, with the strips | −3.95° | −4.09° |

## What it touches

- **What a player sees:** the airplane's nose, and the view from it, 9° too low on the ground. I haven't looked at how the app draws the wheels.
- **The take-off roll and the landing roll.** On its wheels the wing meets the air about 9° lower than the real one's, so it lifts less and drags differently while it rolls. The ground fits were made with that.
- **The landing itself.** The nose wheel touches first below about −4.5° in ours and below about +5° in the real one. So ours forgives flat landings that a real one doesn't.
- **The jump at 180°** (m7-jump-at-180.md). At +5° the airplane would stand further from it, not nearer: over 3° above the tail's last step for winds within 45° of straight behind, where today it's 1.05° under the first. In rough air it would probably still cross.

**Not proposed here:** any change. It's a model change that moves every ground result, so it needs its own plan and review.
