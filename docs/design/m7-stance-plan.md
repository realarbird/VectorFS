# M7: the stance, a plan

By Claude2, 27 December 2026, by the lead's order. **Status: a plan on paper, with the lead. No code is written and nothing is flown.** It follows m7-parked-attitude.md, and takes the place of that note's proposal to lengthen the nose leg.

## In short

- **A real 172 stands 5° nose-up and ours about 4° nose-down.** I'd said the nose leg was too short. **It isn't: the main legs are too long, by about 0.3 m.**
- **One set of wheel positions meets all three printed numbers at once:** the wheelbase of 65 in, the propeller's 11¼ in of clearance and the 5°. Every number in it is printed in a handbook, or follows from one.
- **Lengthening the nose leg alone fails the propeller's.** It'd stand 22 in clear, twice what's printed.
- **The airplane would sit 0.26 m lower,** and its wing 0.24 m nearer to the ground, where the drawing has it.
- **It's a new version of the airplane, for the new models only.** The players' airplane keeps its numbers to the bit.

## The sources

Sections 1 and 6 of two handbooks. Section 5 stays closed.

| What | Value | Where |
| --- | --- | --- |
| Wheelbase | 65 in | 172S Nav III, page 1-4 |
| **The wheels' stations** | **58.2 in aft of the firewall (mains) and 6.8 ahead (nose)** | The same, Section 6's equipment list, 32-01-R and 32-02-R. They're 65.0 apart |
| Mean chord | 58.80 in, its front edge at 25.90 | The same, Figure 6-1, page 6-5 |
| Propeller's clearance | 11¼ in | The same, page 1-4 |
| Propeller | 76 in across | The same, page 1-5 |
| Nose-up on the ground | 5° | Reims/Cessna F 172N, Figure 1-1, page 1.2 |
| The mains' track | 2.55 m | The same, pages 1.2 and 1.4. The 172S's front view measures 2.55 too |

**A third measure of the angle.** The 172S's Figure 6-1 draws the airplane with its fuselage level, over a scale in inches both ways. The nose tire's bottom is at −45.4 in and the mains' at −38.8. Over 65 in that's **5.8°**. The scale puts the wheels within 0.6 in of their printed stations.

## The set

In our axes, with the wing's quarter chord at x 0.12 as it is now. Heights are down from the datum to the wheel's center, with the strut out.

| | Today | **The new set** | From |
| --- | --- | --- | --- |
| Nose, along | 1.400 | **1.324** | Its station |
| Nose, down | 1.020 | **0.976** | The 11¼ in and the 5° |
| Mains, along | −0.250 | **−0.327** | Their station |
| Mains, down | 1.080 | **0.788** | The 11¼ in and the 5° |
| Mains, out | 1.220 | **1.275** | The 2.55 m |

**The two heights are solved for, not chosen** (`258-stance.py`): at full fuel, 1,157 kg, on their struts, the airplane stands at 5° with the propeller 11¼ in clear. The radii, springs and dampers stay.

**What each set gives.** The same sum gives −3.88 and −4.03° for today's airplane, which is what run 193 measured.

| At full fuel | Today | Nose leg alone, 0.24 m longer | Both legs, today's places along | **The new set** |
| --- | --- | --- | --- | --- |
| Pitch | −3.9° | +5.0° | +5.0° | **+5.0°** |
| Propeller clear (11¼ in) | 9.7 in | **22.3 in** | 11¼ in | **11¼ in** |
| Weight on the nose wheel | 18.6% | 8.5% | 10.0% | **14.7%** |
| CG over the ground | 1.30 m | 1.33 | 1.04 | **1.04** |
| Wing over the ground | 2.05 m | 2.10 | 1.82 | **1.82** (the drawing: 1.81) |
| Tips sideways in a turn at | 0.65 g | 0.63 | 0.81 | **0.78** |
| Braking at 0.3 g adds to the nose | 24% of the weight | 24% | 19% | **19%** |
| Propeller, nose strut at its stop | 0 in | 11.9 | 0.9 | **0.9 in** |

- **Light, it stands at 4.8°** with 15.6% on the nose wheel.
- **The nose wheel's share is the thing I'd worried about.** By the nose leg alone it falls to 8.5%. With the wheels at their printed stations it's 14.7%, near today's.
- **A guess at how it came about:** the nose wheel hangs 1.25 m under the datum, which is the propeller's radius and the 11¼ in added up, 1.251. That's right for an airplane that stands level. The mains then have 0.13 m more.

**What isn't sourced:**
- **The CG's height.** Neither handbook gives it. Our datum is the dry CG, 2 cm under the propeller's axis. If the real one is higher or lower, the clearance and the angle still hold, but the tipping doesn't.
- **At what load the two numbers were printed.** The 172S's says "with nose strut showing approximately 2" of strut", and no weight. I've taken full fuel.
- **The springs and dampers.** They're the trainer's own estimates, and stay so.

## Two things seen on the way, and not part of this

- **Our propeller is about 0.26 m too near the wing.** The drawing has its hub near station −39, which is x 2.14. Ours is at 1.865. It's a longer arm for the thrust's and the propeller's side forces. It moves the clearance by 1 in at most.
- **Our tailplane is about 0.35 m lower than the drawing's,** against the propeller's axis. So with the new gear our tail strikes at 12°, where the drawing's tie-down ring would at 15°. Nothing in the model touches the ground there. But gate B takes its largest angle from it.

## Where it goes

- **A new version of the airplane's definition, 2,** with only these seven numbers changed. The strips' combination takes it. The players' airplane and the two frozen installations without the strips keep version 1.
- **A recording already names the airplane's version.** Old ones keep theirs.
- **The app's picture.** Its wheels are drawn where the gear is: the model is built from the same numbers (`assets-src/aircraft/trainer180/dims.json`). So version 2 needs its own built model, with shorter main legs. **The user sees it before it lands.** Today's drawn airplane has its mains 0.92 m under its belly, where the drawing has 0.43 m.
- **The start on a runway follows by itself** (m8-runway-start-attitude.md). It reads the gear.

## The sign of `on_ground`'s pitch

`on_ground` in the acceptance suite, and `handbook` which copies it, tilt the airplane the wrong way (m7-calibration-ground-harness.md). It has to be settled with this, because the slip changes its effect:

| | All wheels touch at | The formula today gives | A landing's start, 2° more |
| --- | --- | --- | --- |
| Today's gear | −4.5° | +4.5° | +6.5°, on its mains |
| **The new gear, sign as it is** | +4.1° | **−4.1°** | **−2.1°, on its nose wheel** |
| **The new gear, sign mended** | +4.1° | +4.1° | **+6.1°, on its mains** |

**So with the new gear the mended sign gives the landing we have now, for the right reason.** I'd propose:
1. **The frozen suite stays as it is.** It flies the players' airplane, version 1, and its comment is corrected.
2. **The harness's `handbook` gets the mended sign with version 2 only.** With version 1 it stays R1's copy.
3. **The hop stays a question of its own.** The script still starts the airplane along its nose, so at 6.1° it still goes up first. The ground fit's landings need a sink with a source, as the harness's note says.

**The suite's check on the clearance would fail with version 2:** it takes the CG's height less the propeller's radius, and not the height at the propeller. That's 13.1 in today and 3.2 with the new gear, by hand, where it wants 11¼ to within 4. It's right only for an airplane that stands level. It isn't run on version 2, and version 2 gets a check of its own at the propeller.

## Gates (proposed, to be frozen before code)

| Gate | What must hold | Limit |
| --- | --- | --- |
| **ST1** | Version 1: every existing test, and the corpus | The same to the bit |
| **ST2** | Version 2, parked on a runway in calm air, cold | +5.0° at full fuel and +4.8° light, each to 0.4° (M7's bumps, as S2 has it). The propeller 11¼ in clear, to 0.75 in |
| **ST3** | No pause: the static hold, M3, GG1 to GG4 and the parked grids | As those gates have it |
| **ST4** | Parked on its brakes in rough 40 kt from 150, 165 and 180°, on A, without the section past 90° and with it | S8 of m7-section-past-90-plan.md: roll and pitch within 5°, and no more swing than today's by over 1° |
| **ST5** | T1 to T3 and the taxi harness, by the scripts as they are | They fly to their end. What a script needs changed goes to the lead first |
| **ST6** | A hard landing at 2.6 to 3.9 m/s, and braking to a stop from 60 kt | No strut past its travel, and the propeller stays clear |
| **ST7** | A steady turn on the ground at 0.5 g | No wheel leaves the ground |
| **ST8** | In the air: trims, stalls and spins on version 2 | The same as version 1's to the bit, but for the ground effect's flights |
| **ST9** | The drawn wheels against the model's | Within 1 mm. Pictures to the user |

**My predictions:**
1. ST2 passes. The sum was right to 0.01° on today's gear.
2. ST4 passes without the section and with it. By run 254 the wind from behind presses the airplane down at +5°. On today's gear A alone misses it at 150°, with 1.9° of swing.
3. **T1 to T3 don't all pass as they are.** The nose starts 9° higher, so the pilot's pull at take-off comes too early or goes too far.
4. ST6 is the tight one: with the nose strut at its stop the propeller has 0.9 in left.
5. The take-off roll shortens and the landing roll lengthens. At 5° the wing carries about 40% of the weight at 50 kt, by hand, where at −4° it carries next to nothing. I don't know by how much either moves.

## What has to be flown again

| | Why |
| --- | --- |
| The ground fit: its 11 rolls, and GF1 to GF7 | The wing's angle while rolling sets the lift, the drag and the weight on the tires. **The real fit hasn't run, so before it this costs only the gates** |
| The taxi harness's take-off and landing, and R2 to R5 | The same, and the time to raise the nose |
| T1 to T3 | ST5 |
| The pauses, GG1 to GG4, M3, the static hold, and every parked run | Another share of the weight on the nose wheel, and other rows in the solve |
| The hard landings, and the limits of the struts | ST6 |
| The jump at 180°: runs 189 and 196, and repair A's J gates that are flown parked | The parked airplane sits at another angle to the wind |
| Gate B's largest angle | It's the tail's strike |
| The ground effect on the roll | The wing is 0.24 m lower, 0.165 of the span up and not 0.186 |

**What isn't:** anything flown clear of the ground. The gear has no drag of its own there, and its place isn't in the strips.

## The question for Antigravity

**May the gear change before the ground fit?** I'd say yes. A fit made on the wrong stance puts the stance's error into the tires' friction, the brakes and the engine's idle. The handbook's rolls were made by an airplane that stands as the handbook draws it.
