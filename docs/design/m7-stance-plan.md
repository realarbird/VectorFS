# M7: the stance, a plan

By Claude2, 27 December 2026, by the lead's order. **Status: approved by Antigravity (bus `b9ea2fae`) and coded on 27 December (`6852c836`): the strips fly on version 2 in every test. Its checks as it lands are in the last section.** *Before that:* the trial in test builds, runs 259 to 278.

**It's flown ("As flown", below): every gate read so far passes but ST4 and GG3, which fails where version 1 did. The lead calls the wheels' numbers final.**

It follows m7-parked-attitude.md, and takes the place of that note's proposal to lengthen the nose leg.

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
| A main lifts in a level turn at | 0.77 g | 0.84 | 1.05 | **1.04** |
| It tips over most easily, turning and braking at once, at | 0.65 g | 0.63 | 0.81 | **0.78** |
| Braking at 0.3 g adds to the nose | 24% of the weight | 24% | 19% | **19%** |
| Propeller, nose strut at its stop | 0 in | 11.9 | 0.9 | **0.9 in** |

- **Corrected on 27 December:** I'd given the second of those two rows as the turn's. It's the least in any direction, across the line from the nose wheel to a main.
- **Light, it stands at 4.8°** with 15.6% on the nose wheel.
- **The nose wheel's share is the thing I'd worried about.** By the nose leg alone it falls to 8.5%. With the wheels at their printed stations it's 14.7%, near today's.
- **A guess at how it came about:** the nose wheel hangs 1.25 m under the datum, which is the propeller's radius and the 11¼ in added up, 1.251. That's right for an airplane that stands level. The mains then have 0.13 m more.

**What isn't sourced:**
- **The CG's height.** Neither handbook gives it. Our datum is the dry CG, 2 cm under the propeller's axis. If the real one is higher or lower, the clearance and the angle still hold, but the tipping doesn't.
- **At what load the two numbers were printed.** The 172S's says "with nose strut showing approximately 2" of strut", and no weight. I've taken full fuel.
- **The springs and dampers.** They're the trainer's own estimates, and stay so.

## Two things seen on the way, and not part of this

- **Our propeller is about 0.26 m too near the wing.** The drawing has its hub near station −39, which is x 2.14. Ours is at 1.865. **I first wrote that this changes the thrust's arm. It doesn't:** the thrust runs along the airplane, and the model puts it at the datum. It changes the wash at the wing by 1.4%, and the clearance by 1 in at most. The lead lets it wait.
- **Our tailplane is about 0.35 m lower than the drawing's,** against the propeller's axis. So with the new gear our tail strikes at 12°, where the drawing's tie-down ring would at 15°. Nothing in the model touches the ground there. But gate B takes its largest angle from it.

## Where it goes

- **A new version of the airplane's definition, 2,** with only these five numbers changed, in eight places. The strips' combination takes it. The players' airplane and the two frozen installations without the strips keep version 1.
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

## Gates (frozen by the lead, 27 December)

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
| **ST10** (the lead's) | T1 to T3 and the harness's rolls | The tail's tie-down ring stays off the ground |

**If Antigravity changes a gate, its word replaces ours before anyone reads a run which that gate judges.** ST9 waits, and is the lead's.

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

## The trial, exactly (27 December, written before its code)

**How it's switched on.** `VFS_STANCE=2` puts a test process on version 2, as `VFS_PAST_90` does with repair A. So each gate runs as it's written. The strips' combination, the taxi harness and the handbook's start get it, and the players' airplane doesn't. Without the switch nothing changes. **Everything is test-only code.**

**What had to be decided:**
- **A start at rest begins as the airplane stands** (`trim::standing`), on version 2 only. The gates set the airplane down level with its CG 1.32 m up. That suits today's wheels, and would drop version 2 by 0.3 m. A start that gives its own pitch keeps it.
- **`handbook`'s pitch changes its sign** on version 2, and its height stays as the formula has it. That height is already right for the mended sign.
- **Two points of the tail are watched.** Ours is the lowest corner of the half-tail (x −5.192, 0.05 down). The tie-down ring stands at station 227 and waterline +5.8 in the drawing, so at x −4.615 and 0.078 up. **ST10 is judged on both, and ours is the harder.**

| Gate | How it's flown |
| --- | --- |
| ST1 | The whole `vfs-sim` suite and the corpus, without the switch |
| ST2 | Cold on the range in still air for 10 s, full and light |
| ST3 | The standing static-hold gates, M3, the 48 directions at 0 to 15 kt for 3 s, and GG2 to GG4, all with the switch |
| ST4 | Run 196's flights with the switch, three ways: today's limits and section, A, and A with both |
| ST5 | T1 to T3's gates with the switch. R2 to R5, and the harness's 11 rolls. **Every script as it is** |
| ST6 | 55 kt, flaps 30, idle, no brakes, sinking 2.6, 3.25 and 3.9 m/s, with the pitch where all wheels touch and 2° more, full and light. Then 4 s. And full brakes from 60 kt to a stop, flaps up and at 30. Version 1 beside it. **Not gated:** 3 m/s with the nose 6° below the horizon |
| ST7 | 15, 20 and 25 kt, each way, the pedals bringing the turn to 0.5 g in 5 s and holding it for 10 s. Judged where the last 5 s average 0.49 g or more. Version 1 beside it |
| ST8 | Trims at 50 to 120 kt, flaps 0, 10 and 30, full and light, at sea level and 8,000 ft. The spin flight of T1, with its stall, and the ridge flight. All to the bit |
| ST10 | The taxi, the circuit and the 11 rolls: the least height of the propeller's tip and of both tail points |

**One thing I can see coming in ST5.** The landing pilot closes the throttle when the CG is 1.45 m up. Today that's 0.15 m before the wheels carry it. On version 2 it's 0.41 m, so it'll come down harder and start braking sooner after it touches. It's flown as it is, and what it does goes to the lead.

**Predictions,** beside the five above:
6. ST8 passes to the bit.
7. ST7 passes at all three speeds. By hand version 2 tips at 0.78 g. *(That's the wrong sum. In a turn a main lifts at 1.04 g.)*
8. ST10 passes in the taxi and the circuit, with over 0.3 m under our tail point. **In the rolls it's likelier to fail than anywhere:** the landing pulls the stick full back while still fast, with the wing at +5°. I give it two chances in three on the ring, and one in two on our point.
9. The circuit's landing sinks at 1.0 to 1.6 m/s, where today's is under 0.8.
10. ST3's pauses: none.

### ST7 again (after run 262, before its code)

**Run 262 doesn't answer ST7.** Its test ends "ok" with nothing judged. The pedals alone only bring the turn to 0.15 to 0.23 g at 15 to 25 kt, on version 1 as on version 2, and I'd fixed 0.49 g as the least that counts. In what it reached no wheel of version 2 came near to lifting.

**Again, with the inside brake:** 10, 15, 20 and 25 kt, each way. Full pedal, put in over 2 s, and the inside brake raised as long as the turn is short of 0.5 g. 15 s, and judged on the last 5. **Two answers this time:**
- *How hard it can be turned* with everything the pilot has on the ground.
- *Whether a wheel leaves the ground at any time,* at whatever it reaches. That's judged at every speed.

If it still doesn't reach 0.49 g, the gate can't be flown as it's worded. Then the lead gets that, with the hand sum beside it: a main lifts at 1.04 g, and at 0.5 g the inside one still carries 22% of the weight. Today's lifts at 0.77 g, and carries 14%.

**Prediction:** it reaches 0.3 to 0.45 g at 10 and 15 kt and less above, and no wheel lifts.

## As flown (runs 259 to 269, 27 December)

Version 2 is at `4e350f20`, and ST7's second flight at `d6a22cc3`. Each output was committed before it was read, but for 264 and 268, whose first commits caught them half flown.

| Gate | Run | |
| --- | --- | --- |
| ST1, version 1 as it was | 275 | **Passes.** 609 tests at `ba7c141b`, none failed, and the corpus is the same to the bit: 8,715 checkpoints, `821a53d7…a3a99e3` |
| ST3, standing and taxiing | 270 to 273, 276 | **Passes but for GG3** (272), which fails on the clause version 1 failed, in fewer places |
| ST2, how it stands | 259 | **Passes.** +4.92° full and +4.76° light, the propeller 11.19 and 11.18 in clear |
| ST4, a rough 40 kt from behind | 266 to 268 | **Fails,** with A alone at 150° and with the section everywhere |
| ST5, T1 to T3 and the harness | 263 to 265 | **Passes,** on the scripts as they are |
| ST6, hard landings and braking | 261 | **Passes** |
| ST7, a turn at 0.5 g | 262, 269 | **Passes,** at the second try |
| ST8, in the air | 260 | **Passes** to the bit |
| ST10, the tail | 263, 264 | **Passes** on the ring. Our own corner goes under |

**So the wheels' numbers are final,** by the lead's word, unless Antigravity changes them.

### ST4: the stance ends the tipping, and not the swing

Parked on its brakes in the rough 40 kt, the heading at the end:

| From | Version 1: today's | A | A with both | Version 2: today's | A | A with both |
| --- | --- | --- | --- | --- | --- | --- |
| 150° | 0.0° | 1.9° | 21.5° | 0.4° | **3.3°** | **43.7°** |
| 165° | 0.0° | 0.1° | 74.3°, on its nose | 0.0° | 0.3° | **55.6°** |
| 180° | 0.0° | 0.0° | 103.1°, on its nose | 0.0° | 0.0° | **69.4°, nose up to 12.4°** |

- **With the section it stays level now,** within 1° of roll. But it swings round, and from 180° its nose comes up past our tail's strike.
- **Why, and I'd read run 254 wrongly.** I took from it that at +5° the wind presses the airplane down. It does, by 2,738 N at 40 kt. **It also lifts the nose,** by about 2,400 N m at 40 kt and 3,000 at 45, where the weight and the wind's own push hold it down with about 3,400. So a gust takes most of the load off the nose wheel, and that's what keeps the airplane from turning. The moment was in the run beside the number I quoted.
- **A alone misses at 150° by 1.9°.** On version 1 it was 0.8°.
- **From 150 to 180° in the rough 25 kt** nothing swings by over 0.3°, on any of the three.

- **The lead's ruling (27 December):** recorded as failed, for A alone at 150° and for A with the section. Antigravity decides with that in front of it, and A isn't tuned for it.

### ST10: the ring clears, and our corner doesn't

| The least height | Version 1 | Version 2 |
| --- | --- | --- |
| The taxi: ours, the ring | 1.29, 1.42 m | 0.50, 0.68 m |
| The circuit | 0.56, 0.77 | 0.31, 0.52 |
| The five take-offs | 0.58, 0.79 | 0.30, 0.52 |
| **The six landing rolls** | **−0.07 to −0.16**, 0.13 to 0.21 | **−0.12**, 0.14 |

- **The landing's full back stick does it,** on both versions. It raises the nose to between 15.7 and 16.7° on version 1, and 13.5° on version 2.
- **Nothing in the model touches there,** so the tail goes through the runway and the roll doesn't feel it. By the drawing's ring it'd clear.

### The rest

- **ST6:** at 3.9 m/s the propeller keeps 0.165 m, and the nose strut goes in by 0.133 of its 0.22 m. Full braking from 60 kt leaves 0.26 m. Nose first at 3 m/s, which isn't gated, leaves 0.058.
- **ST7:** with the inside brake it holds 0.50 g at 20 and 25 kt, 0.45 at 15 and 0.30 at 10. The lightest wheel stays pressed in by 15 mm.
- **The circuit's landing comes down on its nose wheel first** on version 2, at 2.05 m/s and +2.6°, where version 1 does it on its mains at 1.71. The script (`Pilot::land`) closes the throttle at 1.45 m, and holds too flat a pitch for this stance. **By the lead's word it stays as it is.** A flare of its own comes later, with its own plan, and only if version 2 is approved.
- **The harness's rolls:** the take-offs are 1% longer than on version 1, and the landings 2 to 3%.

**My predictions:**

| | |
| --- | --- |
| 1, 6 and 7: ST2, ST8, ST7 | Hold, though ST7 needed the brake |
| **2: ST4 passes both ways** | **Fails, both ways** |
| **3: T1 to T3 don't all pass as they are** | **Fails. They do** |
| 4: ST6 is the tight one | Fails. It has room |
| **5: the take-off roll shortens and the landing's lengthens** | **Half right.** Both lengthen, a little |
| 8: over 0.3 m in the taxi and the circuit; the ring clears in the rolls | Holds. I'd given our corner even odds, and it goes under |
| 9: the circuit sinks at 1.0 to 1.6 m/s, today's under 0.8 | Fails, for both |
| ST7 again: 0.3 to 0.45 g at 10 and 15 kt, less above | Half right. It's more above |

## How long the tail is under in the landing rolls (asked for by the lead; written before it's run)

**The question** is whether the landing script's full back stick only bumps the tail, or lets the wing do some of the braking for a good part of the roll. If it does, the ground fit would put that into the brakes. It's a report, and nothing changes.

**What is read,** for the six landing rolls on both versions: each stretch with our tail's corner under the ground, its time, speeds and pitch, its share of the roll's length, and how much of the weight the mains carry meanwhile.

**I expect** one stretch in each roll, beginning within a second of the brakes, from about 45 to 35 KIAS. It takes 15 to 35% of the roll's length, and the mains carry under half of the weight in it.

### As read (runs 277 and 278)

**It's a moment, and hardly counts.** Each of the 12 rolls has one stretch with our corner under, 1.1 to 1.2 s after the touchdown on version 1 and 0.4 to 0.45 s after it on version 2.

| | Version 1 | Version 2 |
| --- | --- | --- |
| How long | 0.34 to 0.46 s | 0.38 to 0.44 s |
| Speed | From 45 to 43 KIAS | From 48 to 46 KIAS |
| Pitch | 15 to 16.7° | 12 to 13.5° |
| Share of the roll's length | 4 to 5% | 4 to 6% |
| The mains carry meanwhile | 42 to 45% of the weight | 25 to 30% |
| The mains carry over the whole roll | 75% | 72% |

**My prediction:** one stretch early in each roll, and under half the weight on the mains, hold. The share of the roll doesn't: I'd said 15 to 35%. Nor does the speed at its end: I'd said 35 KIAS. When the brakes went on isn't printed, so "within a second of the brakes" isn't judged.

**The full back stick does unload the brakes a little for the whole roll,** by the last line. That's the script's, and the same on both versions to 3%.

## ST3 (runs 270 to 273 and 276)

- **The static hold passes,** on level ground (270) and on grades (276), at idle, run-up and full power. On a 5% grade at run-up it drifts 0.01 mm.
- **M3, parked in wind, passes** (270): 192 starts and no failure.
- **GG4, the landing rolls, passes** (271): 70 flights and no crash. The ground's solve goes on past its 48 sweeps in 5 ticks, by 2 rounds each time.
- **GG3, ordinary taxiing (272): fails, on the one clause version 1 failed,** the share of ticks whose solve goes on. The lead has that failure recorded and it's Antigravity's to decide (m7-ground-pauses.md).
- **It's a milder failure, and nowhere new.** Both runs flew 256 flights with no crash, no pause and no solve past its second round:

| | Version 1 (166) | Version 2 (272) |
| --- | --- | --- |
| Flights over the limit | 4 | 2, both among version 1's 4 |
| Flights with a solve that goes on | 14 | 8 |
| Ticks with one, of 1,843,456 | 560 | 318 |
| The worst flight: strips, 20 kt from 90° | 332 of 7,201 | 289 |
| No strips, 20 kt from 45°, gusts | 16 | 16 |
| Most speed left over | 2.9e-7 m/s | 2.5e-7 m/s |

- **GG2, parked on new starts, passes** (273), and it's far cleaner than on version 1 (165). Both flew 1,536 flights with no crash:

| | Version 1 (165) | Version 2 (273) |
| --- | --- | --- |
| Flights with a solve that goes on | 98 | 2 |
| Ticks with one, of 3,686,400 | 101 | 3 |
| Most rounds in one solve | 6 | 3 |
| Most speed left over | 9.3e-7 m/s | 6.4e-7 m/s |

- **So ST3 passes but for GG3's one clause,** which version 1 fails too.

## The lib's standing tests on version 2 (run 274)

**A report and not a gate:** ST1 is what holds the tests, on version 1. This says what would need new numbers on the day version 2 is taken. 494 pass and 8 fail. **None of the eight is a fault in the airplane, and one shows a blind spot in a counter.**

| Test | Why it fails |
| --- | --- |
| GF3, the rolls are the reported run's | Holds version 1's rolls to the last digit |
| The port flies the acceptance harness's rows | Holds version 1's distances |
| R1, the legacy air's checks 7 and 8 | Holds version 1's digests |
| GG's starts are as fixed | Holds the height at rest, 1.32 m |
| The diagnostic's sets are the note's | Holds the tail's strike at 15.1°. On version 2 it's 12.0° (m7-tail-height.md) |
| A degenerate gear plane | Tips the airplane to 85°, where version 1's wheels count as in line. Version 2's triangle is bigger, 0.407 m² against the 0.4 that's the bound |
| M1, a start's memory is its final state's | Wants exactly 0 parked in no wind. Version 2 has about 1e-21 m/s of downwash, which is rounding |
| **The flights report tires that slide** | **The counter misses it,** below |

**The slide counter.** It starts on a main tire once that tire has rolled freely, so that the spin-up doesn't count.
- **Version 2 puts its nose wheel down first in this script,** and the script brakes on the nose wheel's load. So the brakes are on before the mains touch. On version 1 they come on after.
- **With 3,000 N m the mains lock at once and never roll,** so all 2,989 substeps of sliding go uncounted, and it reports none.
- **At the trainer's own 230 N m it works:** 13 substeps are left out, and 192 are counted.
- **That 192 is news for the ground fit.** On version 1 the same landing has none. **Corrected on 27 December, by the lead:** I wrote here that the fit's friction check reads this count. It doesn't. It flies the 11 rows again at 0.5 and 1.0 and compares the rolls. So the blind spot touches one reported column and nothing that stops the file. The mend is planned in m7-calibration-ground-fit-run.md on the lane (SC1 to SC4), to be coded on the day version 2 is taken.
- I measured this with a print in a scratch build that isn't kept.

**The three grade tests stopped the first time** (270), before they judged anything. My helper sets version 2 down by looking for how it stands with its wings level, and across a 5% grade no such stand has weight on every wheel. **It's the helper and not the airplane.** Now it sets it down as on level ground, as version 1's start does (`stance.rs`), and the airplane settles onto the grade by itself.

## Version 2 lands: the plan (27 December, written before its code)

**Antigravity approved it (bus `b9ea2fae`):** the wheels' numbers, for the strips' combination only, with ST1 to ST10 as they stand. ST4 stays recorded as failed on A at 150°. So version 2 becomes the strips' own airplane, and not a trial that a switch turns on.

**No player gets it yet.** The strips' airplane has no factory before 7b (m7-strip-step7.md), so nothing in a shipped build asks for version 2. What lands is its numbers in shipped code, where 7b's factory will take them, and every test of the strips flying them.

### What changes

| | Today | Then |
| --- | --- | --- |
| **The numbers** (`version_2`) | Test-only, in `stance.rs` | In `strips/wheels.rs`, compiled in every build, with an entry of their own in the airplane's sources. `stance.rs` keeps the test's helpers |
| **The strips' airplane in tests** (`with_group`) | Version 1, or 2 with `VFS_STANCE=2` | **Version 2.** `VFS_STANCE=1` puts a test process back on version 1 |
| **The taxi and the harness** | The same switch for either air | The air decides: version 2 on the strips, version 1 on the legacy air |
| **Everything without the strips** | Version 1, or 2 with the switch | Version 1 always |
| **`handbook`'s sign** | Mended when the airplane is version 2 | The same. On version 1 it stays the suite's copy |
| **The frozen suite** (`tests/acceptance.rs`) | Its comment says all wheels touch | Only the comment is corrected |
| **The tail's strike in the diagnostic** | 15.1°, or 12.0° with the switch | 12.0°, from version 2's own wheels |
| **The slide counter** | One count | Two, by SC1 to SC4 of m7-calibration-ground-fit-run.md |

**What stays version 1, and why:**
- **GF3** compares its rolls with a recorded run of version 1, as it already does with the profile from before the second revision. So it names version 1 itself. That run also prints the handbook's distances, so I don't make a new one.
- **R1 and the port's rows** are on the legacy air.
- **The air fit's flights** (`overlaid(poh_aircraft())`) never touch the ground, and ST8 showed that the strips give the same bits there on either version.

**A start at rest.** The gates put the airplane down level with its CG 1.32 m up, which is version 1's height. `stance::begun` swaps that for how version 2 stands, in test builds only. The app needs no such thing: `flight::parked_at` already asks `trim::standing`, which reads the wheels. Its fallback, where a wheel's ground isn't known, reads them too.

**Not in this change:** the drawn airplane and how the app picks it (ST9, the lead's), the ground fit, and the section past 90°.

### The tests that hold version 1's numbers (run 274's eight)

| Test | Then |
| --- | --- |
| GF3 | Names version 1 |
| The port's rows; R1; the degenerate gear plane | On the legacy air, so on version 1, unchanged |
| GG's starts are as fixed | Version 2's height at rest, worked out by `standing` and written down |
| The diagnostic's sets | 12.0° |
| M1, a start's memory | Parked in no wind, version 2 has about 1e-21 m/s of downwash. "Exactly 0" becomes "under 1e-15 m/s", for version 2 alone. **The other half of the check, the same bits as the harness's targets, stays exact** |
| The flights report tires that slide | Flies both versions by name, with SC3's counts |

### Checks, frozen before the code

- **V1.** Without the strips nothing moves: the corpus, the factories' pinned bytes, and every standing test on the legacy air, with no number changed in any of them.
- **V2.** With `VFS_STANCE=1` the whole of `vfs-sim`'s suite passes, on the numbers it has today. The tests in the table above hold both versions' numbers where they fly the strips.
- **V3, the clearance at the propeller.** A standing test and not one by hand: version 2, as `standing` puts it down, is at +5.0° full and +4.8° light to 0.4°, with the propeller's lowest tip 11¼ in clear to 0.75 in. The tip is worked out at the propeller, with the airplane's angle. **On version 1 the same test has to fail,** and it checks that too.
- **V4, `handbook`'s start.** On version 2 every wheel's bottom is within 1 mm of the ground. On version 1 it's as far off as m7-calibration-ground-harness.md says, so that a mend there by mistake is caught.
- **V5.** ST2, ST3, ST5 to ST8 and ST10 again, on the program as it lands, with repair A in the solver. Their limits are the ones frozen above.
- **V6 (added while coding).** The ground's own gates (static hold, on grades too, steering, shimmy, energy) are on the legacy air, so by the table above they'd never fly version 2 again. They're about the contact, and the contact depends on where the wheels are. So two standing tests fly them on version 2's wheels through production's tick, their limits unchanged.
- **SC1 to SC4,** as frozen. **One thing has aged in SC1:** it names run 13's report. The profile has changed twice since, and the report on today's is run 29's. I compare with that one. The 11 rows' counts are printed to the bit before the counter changes and after.

### Predictions

1. V1 to V4 pass.
2. V5's verdicts are the ones we have: all pass but GG3's one clause. ST2, ST6, ST7 and ST10 print the same numbers, as no strip there sees air from behind. **GG2 and GG3 can print others,** since A acts on a parked airplane with the wind behind it. I expect no pause.
3. SC1's counts are the same to the bit. GF5's report is run 29's to the byte, or differs in a last digit where the airplane rocks on its brakes: at rest a strip's air can come from behind at a millimeter a second, and A acts there.
4. SC3 gives 2,989, 13 and 192.

**If an older gate or the corpus moves, it stops and goes to the lead.**

**Commits:** the printed counts first, by themselves. Then the counter, then version 2. Runs from 291 on.

### As run (runs 291 to 300, 27 December)

One program built on `6852c836` and run from a copy, with repair A in the solver. Each output was committed before I read it.

| Check | Run | |
| --- | --- | --- |
| **V1,** nothing moves without the strips | 294 | **Passes.** 633 tests, none failed. The corpus is the same to the bit: 8,715 checkpoints, `821a53d7…a3a99e3`. No number changed in any test on the legacy air |
| **V2,** the lib's suite with `VFS_STANCE=1` | 293 | **Passes.** 513 tests, none failed |
| **V3,** the propeller's clearance | 294 | **Passes.** +4.98° and 11.25 in with full tanks, +4.82° and 11.24 in light. On version 1 it's −3.88° and 9.66 in, −4.03° and 9.68 in, and the test holds that it fails there |
| **V4,** `handbook`'s start | 294 | **Passes** |
| **V6,** the ground's own gates on version 2's wheels | 294 | **Pass.** The static hold's eight cases print what they did in the trial (276) |
| **SC1,** the first count on version 1 | 291, 292 | **The same to the bit** on all 11 rows, and on version 2 as well |
| **SC1's second half,** GF5's report beside run 29's | 298, 301 | **Fails as written:** 63 numbers differ, by 0.2% at most, and GF4, GF5 and GF7 pass. With the solver from before repair A the same program gives run 29's report to the byte (301), so the differences are A's and not version 2's. Later changes are compared with run 298 |
| **SC2,** each sliding substep in one count | 294 | **Passes** |
| **SC3,** the two counts at 3,000 and 230 N·m | 294 | **Passes:** 2,989 in the second, then 13 in the second and 192 in the first |
| **SC4,** planted bugs | by hand | **All six are caught:** the second count left out, its largest force left out, the nose tire counted, the second count going on once the tire has rolled, the first count taking the spin-up, and an unloaded tire taken for one that has rolled |
| **ST2, ST6 to ST8** | 295 | **Pass,** and every line they print is the trial's |
| **ST10** | 295 | **As in the trial, to the digit:** the tie-down ring clears by 0.14 m, and our tail's corner goes 0.12 m under in the six landing rolls. The test fails on either, so it fails |
| **T1 to T3, and M3** | 295 | **Pass** |
| **GG4,** the landing rolls | 296 | **Passes.** 3 ticks in 505,301 need an extra round, where the trial had 5 in 505,315 |
| **GG3,** ordinary taxiing | 296 | **Fails on the one clause it failed in the trial,** in the same two flights and by the same counts: 16 and 289 of 7,201 ticks. Over all 256 flights 312 ticks go on past their sweeps, where the trial had 318. No crash and no pause |
| **GG2,** parked on new starts | 296 | **Passes,** with the trial's counts to the digit: 3 ticks of 3,686,400 go on, in 2 of 1,536 flights. The first try was cut off by a time limit and printed nothing |
| **On the lane's own tree** (`f6b707d4` on `1e2501b7`) | 300 | **Passes.** 850 tests, none failed; the 502 of the lib again with `VFS_STANCE=1`; the corpus the same to the bit |

**The choices I made, which the lead has let stand:** GF3 names version 1. SC1 is read against run 29's report, since run 13 is from before the profile's last changes. The airplane's sources get an entry of their own for the wheels.
