# M7: sideslip, measured at full scale

By Claude2, 25 December 2026. **Status: a search for measurements, and one static comparison, fixed before it was run and run once ("As run", at the end). Not reviewed. Reported only: nothing in the model, the profile or a gate changes.** It follows m7-skid-or-roll.md's "What I'd
propose", item 1, which asked for the roll and the yaw from sideslip past the stall, and for the elevator's effect at large angles.

## The source

**[NASA TN D-7149](https://ntrs.nasa.gov/citations/19730016341)** (Greer and others, 1973), "Wind-Tunnel Investigation of Static Longitudinal and Lateral Characteristics of a Full-Scale Mockup of a Light Single-Engine High-Wing
Airplane". It's full size, in Langley's full-scale tunnel, at a Reynolds number of 2.8 million, about a 172's near the stall. α runs from −4 to 24° and sideslip to 8° each way, **with the fin on and off**, at zero, climb and take-off thrust.

| | The mockup | Ours |
| --- | --- | --- |
| Wing | 16.25 m², 11.20 m, 3° of washout, no struts | 16.2 m², 11.0 m, struts only as drag |
| Section | NACA 64₂A215 to 64₁A412 | NACA 2412 |
| Dihedral | 1.5° | 1.5° |
| Body and fin | A Cessna single's: a tall cabin, a slim tail cone, a swept fin (the report doesn't name it) | The loft's, a 172's |
| Heaviest weight | 3,800 lb | 2,300 lb |

**So it isn't a 172, but its body, fin and wing position are close,** and it's the only full-size one I've found.

## What it measured

Read by eye from its figures 13(a) and 16(a), once, zero thrust and no flap. Each is half the difference between 8° each way, per degree, times 10,000, in stability axes about its moment center (13.7% of the mean chord). Good to about 0.5 for C_n and
C_Y and 2 for C_l. **From 20° up the points scatter, and the report's own summary (figure 32) disagrees with my reads there, so I use nothing above 18°.**

| α | C_Y, whole and fin off | C_n, whole and fin off | C_l, whole and fin off | The fin's C_n |
| --- | --- | --- | --- | --- |
| 0° | −94, −55 | +13, −6 | −16, −10 | +19 |
| 4° | −94, −58 | +10, −6 | −15, −12 | +16 |
| 8° | −90, −61 | +9, −4 | −13, −13 | +12 |
| 12° | −89, −69 | +8, −2 | −17, −14 | +10 |
| 16° | −89, −77 | +8, +1 | −21, −18 | +7 |
| 18° | −87, −77 | +9, +2 | −26, −20 | +6 |

- **The body and wing give most of the side force,** 59% of it at α 0° and 87% at 16°.
- **The body turns the nose away from the wind** at low α, and takes back about a third of what the fin gives.
- **The fin loses two thirds of its yaw** between α 0 and 16°. The whole airplane's yaw changes much less, because the body's part goes away at the same time.
- **The rudder keeps its effect** to 16°, at 0.0009 to 0.0010 per degree with no thrust (figure 57). So 25° of rudder would hold about 30° of sideslip there, if both were straight lines that far. That's what the F 172N did for 3 s.

**What our model has instead, from its code:** the body is one drag force at one point, 0.19 m², and a rolling moment for the high wing. It has no side lift and no yaw. By hand its C_Y is −2 on this table's scale, against −55 to −77.

## The other two questions

- **The elevator at a tail α of 20 to 45°:** nothing at full scale. TN D-7149 shows the elevator's effect flat to α 20° (figure 50), where its tail hasn't stalled. NASA CR-3097 (used in m7-strip-rotary-balance.md) and
  **[NASA CR-3201](https://ntrs.nasa.gov/citations/19800023828)** (1980), another high-wing single, tested theirs deflected from α 8 to 90°, at a Reynolds number of 119,000. CR-3201's is a tail that moves whole. Those are the candidates.
- **Sideslip past 24°:** CR-3201 also has its airplane at 10° of sideslip from α 8 to 90° (figures A7 to A12), at that same small scale. Two of them are read at the end.
- **The skid's vane:** below.

## The F 172N's vane, and one more of its flights

m7-skid-or-roll.md asked whether 44a's 5 to 8° of sideslip before its rudder went in was the vane's own error. If it was, the skid was really 19 to 28°. I read the sideslip in the report's other plots, by eye, with the wings about level and before
any rudder ([EASA.2008/03](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf), pages 127 to 134):

| Flight | Power lever | Speed | The vane's sideslip |
| --- | --- | --- | --- |
| 44a, 0 to 5 s | 45% | 65 to 58 kt | −1 to +2° |
| 5, 0 to 4 s | 47% | 56 to 50 kt | +3 to +4° |
| 82, 0 to 9 s | 49% | 67 to 65 kt | −1 to +3° |
| 90, 0 to 11 s | 57% | 77 to 68 kt | 0 to +3° |
| 66a, 0 to 11 s, 20° of flap | 65% | 58 to 44 kt | 0 to +4° |
| 69a, 0 to 5 s | **Idle** | 61 to 51 kt | **−4 to −2°** |
| 44a, just before the rudder | 45% | 48 kt | +8° |
| 5, just before it dropped a wing | 47% | 43 kt | +9° |

- **The vane has no fixed error of 5 to 8°.** Its zero is within about 4°, either way.
- **The sideslip grows as the speed falls with power on,** and it's the other way at idle. That's what a propeller does when the pilot doesn't correct for it, and in 44a and 5 the rudder stayed near 1 and 3°.
- **So the skid's 27 to 33° stands,** to about 4°. m7-skid-or-roll.md's way out, "if the vane read 8° high, the fin may be right", goes.

**Flight 90 held a sideslip for 8 s** (15 to 23 s): 17 to 18° of rudder, 17 to 23° by the vane, 62 to 54 kt, the heading within 4°. Its yaw balanced, then, at about 1° of sideslip for each degree of rudder. In K2 our model's nearest balance with 25° of
rudder was at 15°. Its bank was 12 to 17° to the left, and I can't square that with a steady heading and wind from the right, so I use its yaw only.

## The comparison, fixed before it's run

**The states:** our harness on the revised profile, no rates, 53.3 kt (the tunnel's 90 ft/s), no flap, controls at zero. α 0, 4, 8, 12, 16 and 18°, and sideslip 8° each way. The memory is settled at each. **The loads** are the wing's, the tail's,
the fin's and the body's. The propeller's and the engine's torque are left out, since the tunnel's thrust was zero.
They're moved to 13.7% of our mean chord and turned into stability axes, then halved and divided as the table's are. *Fin off* is the same less the fin's own.

**Predictions.** They aren't blind: I know K2, K3 and the body's code.

1. The body and wing's C_Y is under a fifth of the measured one at every α.
2. Fin off, our C_n is within 2 of zero at 0 to 8°, where the measured is −4 to −6.
3. Whole, our C_n is over 15 at 0 to 8°, where the measured is 9 to 13.
4. **Our fin keeps over 0.8 of its yaw from α 0 to 16°,** where the measured one keeps about 0.4.
5. Our C_l is within 4 of the measured at 0 to 8°, and under two thirds of it at 16 and 18°.

| Result | What follows |
| --- | --- |
| 1 to 4 hold | The body's side force and yaw, and what the body and wing do to the fin at high α, are missing from the model, with a full-scale measurement of each. I'd propose a sourced change for review, before the air fit is run for real if the lead agrees |
| 4 fails | The fin isn't too strong at high α, and the skid's yaw needs another cause |
| 5 fails low | The roll from sideslip is too small past the stall, not too large, so it isn't what rolled 44a over |

## As run

Run once at `4df693a3`, its output committed unread (`m7-strip-runs/143-sideslip-at-full-scale.txt`). Ours, then the full-size airplane's, on the same scale:

| α | C_Y, whole | C_Y, fin off | C_n, whole | C_n, fin off | C_l, whole | The fin's C_n |
| --- | --- | --- | --- | --- | --- | --- |
| 0° | −57, −94 | −3, −55 | **+21, +13** | 0, −6 | −13, −16 | +21, +19 |
| 4° | −55, −94 | −2, −58 | **+21, +10** | 0, −6 | −11, −15 | +21, +16 |
| 8° | −54, −90 | −3, −61 | **+21, +9** | 0, −4 | −10, −13 | +20, +13 |
| 12° | −52, −89 | −2, −69 | **+20, +8** | +1, −2 | −8, −17 | +20, +10 |
| 16° | −50, −89 | −2, −77 | **+20, +8** | +1, +1 | −6, −21 | +19, +7 |
| 18° | −49, −87 | −2, −77 | **+19, +9** | +1, +2 | −3, −26 | +18, +7 |

**All five predictions held.** They weren't blind.

- **Our airplane turns into the wind too hard:** 1.6 times the full-size one at α 0°, over twice from 4°, and 2.4 times at 16°.
- **At α 0° our fin is right,** within a tenth. What's wrong there is the body, which should take a third of it back and takes nothing.
- **Our fin then stays at full strength,** 0.89 of it at 16°, where the real one falls to 0.37. **The rudder doesn't fall with it** (0.0009 to 0.0010 per degree throughout), so the air at the fin isn't slower. It's turned: the wing and body bend the
  sideslip away from the fin as α rises. In our model that's the profile's one sideslip factor, 0.861, from a relation for small angles, and it doesn't change with α.
- **The body's side force is nearly missing:** 3 to 5% of the measured.
- **Our roll from sideslip is too small past 12°:** a quarter of the measured at 16°, and a tenth at 18°.

**What it says about the skid.** At 30° of sideslip, α 16° and 20° of rudder, what's left of the yaw, + out of the turn:

| | Stability axes | Body axes |
| --- | --- | --- |
| The measured slopes, carried out to 30° | +0.005 | −0.013 |
| Ours (K2, with its power on) | +0.037 | +0.033 |

- **The measured airplane is near its balance and ours isn't.** The F 172N held its skid within about 0.005, in body axes, with its ailerons in too, which these slopes leave out. The slopes were measured to 8° only, so 30° is a stretch.
- **So the yaw half of the skid now has a measured cause.** The roll half has part of one, below.

**The ailerons, read afterwards** from figure 18(b), no sideslip and no thrust. Half the difference of C_l between 10° each way on both ailerons, stability axes, beside K3's (run 137):

| α | The full-size airplane | Ours |
| --- | --- | --- |
| 6 to 8° | 0.033 | 0.044 |
| 12° | 0.032 | 0.040 |
| 16° | **0.031** | **0.016** |
| 18° and up | Not measured | 0.000 at 18 to 19°, then reversed |

- **The real ailerons keep their effect to 16°. Ours have lost over 60% of it by then.** Part of that is where each wing stalls: its outer wing is washed out by 3°, its section is another one, and its lift peaks 1 or 2° later by my reading.
- **With the measured roll from sideslip alone ours would roll over sooner.** The ailerons and the sideslip have to be looked at together.
- I'd expected figures 18 to 20 to go to 24°. They stop at 16°, so past the stall there's still nothing at full scale.

**What it can't say:** the mockup isn't a 172. Its fin, its body and its loading differ, and it stops at 8° of sideslip and, for me, at 18° of α.

## What I'd propose, for review

1. **Three sourced changes to the profile, as one revision,** each from this table and none fitted to a flight:
   - the body's side force from sideslip;
   - the body's yaw from sideslip, which fades out by α 14 to 16°;
   - the fin's sideslip factor falling with α, with the rudder's own effect left alone.
2. **The ailerons near the stall go beside it.** Ours fade 2 to 4° too early against this airplane. Whether that's our wing's stall or the ailerons' own loss is the next static question, before anything is changed for it.
   (Answered in m7-controls-at-the-stall.md: our ailerons add no maximum lift, so they stall their own strips.)
3. **The fade mustn't be carried on past about 18°.** CR-3201's airplane, below, has its turning effect back by 25 to 40°.
4. **It touches things that are approved:** the yaw and roll swing gets slower with a weaker weathercock, so the heading hold's half gain needs its gates again. The spins and gate 7 too. The lead decides where it goes against the air fit.

## Past the stall, at small scale

CR-3201's figures A7 and A8, read by eye after the comparison above: 10° of sideslip, no rotation, controls neutral, body axes, about 0.21 of the chord. A tenth of each is given, as if per degree and × 10,000. Good to about ±3. Below 18° the still points
scatter from −2 to +19, so I don't use them.

| α | C_n | C_l |
| --- | --- | --- |
| 18 to 20° | +11 | −25 |
| 25° | +19 | −25 |
| 30 to 40° | +23 to +26 | −20 to −25 |
| 45 to 50° | +15 to +17 | −20 |
| 55 to 60° | +7 to +21 | −20 to −30 |
| 70 to 90° | 0 to −9 | −25 to −40 |

- **The turning effect is weakest near the stall and comes back,** to about 0.0025 per degree at 30 to 40°, then goes by 70°. At 18 to 20° its 0.0011 is close to the full-size airplane's 0.0009, though the axes differ.
- **The roll from sideslip stays** at 0.002 or more through the stall and past it. Ours is down to 0.0003 at 18°.
- **It's one model at a Reynolds number of 119,000,** so the shape is worth more than the numbers. Ours is put beside it next.

**The run, fixed before its code:** the first comparison's states and loads, with these changes. α 18, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80 and 90°. 10° of sideslip each way, the difference halved. Moments about 0.216 of the mean chord, body axes.
No propeller, no rates.

**Predictions,** knowing K3 and the first run:

1. Our C_n falls all the way from 18 to 70°, with no weak spot near the stall.
2. It's over 15 at 18 to 20°, where theirs is 11, and within 8 of theirs at 30 to 50°. So our fin is too strong near the stall and about right in a spin.
3. Our C_l is under half of theirs from 18 to 40°.

If 2 holds, a fade carried past 20° would make the spin worse, and a change has to stop there. If ours is over theirs at 30 to 50° too, the fin is too strong in the spin as well, and that goes to the lead beside G6.

**As run,** once at `70c7811d`, its output committed unread (`m7-strip-runs/147-sideslip-past-the-stall.txt`). The first comparison repeats to the digit on the same code. Per degree, × 10,000:

| α | C_n, ours | C_n, the small model's | C_l, ours | C_l, the small model's |
| --- | --- | --- | --- | --- |
| 18 to 20° | **+17 to +18** | +11 | −6 to −9 | −25 |
| 25° | +17 | +19 | −10 | −25 |
| 30° | +13 | +23 to +26 | −9 | −20 to −25 |
| 35 to 40° | **+7 to +5** | +23 to +26 | −8 to −7 | −20 to −25 |
| 45 to 50° | **+4 to +3** | +15 to +17 | −7 | −20 |
| 60° | +2 | +7 to +21 | −6 | −20 to −30 |
| 70 to 90° | +2 to −5 | 0 to −9 | −5 to −3 | −25 to −40 |

| Prediction | Result |
| --- | --- |
| 1. Ours falls all the way, with no weak spot near the stall | **Half held:** there's no weak spot, but it rises by 1 to 20°, and by less at 70° |
| 2. Over 15 at 18 to 20°; within 8 of theirs at 30 to 50° | **Failed in its second half:** 10 to 20 short |
| 3. Our C_l is under half of theirs from 18 to 40° | **Held** |

- **Our airplane has it backwards beside the small one.** Near the stall ours turns into the wind too hard. From 35 to 50° it hardly does at all, about a quarter of theirs, and that's where a spin sits.
- **All of ours is the fin's.** Without it we have nothing from 25° up. The small model was in sideslip only with its fin on, so I can't say whether the rest of theirs is its fin or its body.
- **Why our fin dies past 30° isn't traced.** Our strips see less wind along them as the nose rises, so the same sideslip is a steeper angle on the fin, and it may be stalling. That's a guess until it's printed.
- **It may bear on the spin that won't stop (G6),** since yaw is what the rudder has to beat. It may not: a spin's fin meets far more than 10° of sideslip. The next static question is the fin's own force at a spin's angles and rates, beside
  the rotary balance's fin-off runs (figures A55 to A60).
- **For the profile:** the fade has to be a dip near the stall and not a slope carried on. One small model at a low Reynolds number isn't enough to set a number past 20°.
