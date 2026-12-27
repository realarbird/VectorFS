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

## A short proposal, for Antigravity to rule on with the ground fit (25 December)

**Replaced on 27 December by m7-stance-plan.md:** the main legs are too long, and the nose leg isn't too short.

**By the lead's word this isn't for now, and nothing is changed.** The question is whether our gear should stand the airplane as a real one stands, and what that would cost.

**How far (corrected 26 December):** on its loaded struts, lengthening the nose leg by about 0.10 m brings it level, and the handbook's printed 5° needs about 0.24 m. I'd written 0.13 and 0.27 m, which left out that the mains sink further than the nose. At 0.27 m it stands 6.3° nose-up, flown (m8-runway-start-attitude.md, run B).

- **The nose wheel would carry less:** about 8% of the weight at 5° nose-up, where today it carries 19%. That's by hand. It matters for steering and for the nose's own strut.
- **It can also be shared out,** with a longer nose leg and shorter mains, which would keep the CG's height.

**The three positions need a source first.** The 172S handbook's page 1-4 prints a wheelbase of 65 inches, 1.651 m, and ours is 1.65. It gives no number for the legs. It does print the propeller's clearance over the ground, 11¼ inches or 0.286 m, which with the hub's height on the airplane would fix the nose leg. So there are two numbers to aim at, that one and the F 172N's 5°, and neither has been tried against ours.

**Where it would go:** the positions are in the legacy trainer's own definition, and its flights are frozen to the bit. So the legacy stays as it is, and only the new models' airplane changes, under a new version.

**What would have to be flown again:**

| | Why |
| --- | --- |
| The ground fit: its 11 rolls, and GF1 to GF7 | The wing's angle while rolling sets the lift, the drag and the weight on the tires. The real fit hasn't run, so doing this first costs only the gates |
| The taxi harness's take-off and landing, and R2 to R5 | The same, and the time to raise the nose |
| T1 to T3: the taxi, the circuit and the landing roll | The pilots' scripts were tuned on today's attitude |
| The pauses, GG1 to GG4, and every parked run | Another share of the weight on the nose wheel, and other rows in the solve |
| M3 and the static hold | The same |
| The hard landings, and the limits of the struts | The mains now touch first at a flat landing |
| The jump at 180°: runs 189 and 196 | The parked airplane sits at another angle to the wind |
| The tail's clearance as the nose comes up | It starts 9° nearer to the ground |
| What the app draws: the wheels, the shadow and the view from the seat | Not looked at |

**What wouldn't change:** anything in the air. The gear carries no drag of its own there but the body's, and its place isn't in the strips.

**I'd do it before the real ground fit and not after it.** A fit made on the wrong attitude would put the attitude's error into the friction and the engine's idle.

## A sign to check in two test starts

**The handbook tests' ground start pitches the airplane the wrong way.** `on_ground` in `tests/acceptance.rs`, and `handbook` in `ground/taxi/air.rs` which copies it, mean to start "at the attitude that puts all wheels on the ground". They pitch it 4.5° nose-up, where these three positions need 4.5° nose-down. By hand the nose wheel then starts about 0.22 m in the air and the mains 0.04 m into the ground. With the other sign, and the height they already compute, all three just touch.

- **The take-offs** hold their brakes for 5 s first, so the airplane has come down onto its nose wheel by then. I'd expect little effect.
- **The landings** ask for 2° more than that, dropped 0.15 m. So they touch down at 6.5° nose-up, where the wheels' own attitude and 2° would be 2.5° nose-down. The first is nearer to a real landing. But it isn't what the code says it does.
- **I've read this in the code and worked it out by hand, and haven't run it.** Both are frozen tests, so I've changed nothing. It's the lead's and Antigravity's to rule on.
