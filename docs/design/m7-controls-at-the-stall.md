# M7: what a control does when its surface stalls

By Claude2, 25 December 2026. **Status: the sources are read, and one static test was fixed before its code and run once ("As run"). Not reviewed. Nothing in the model changes.** The lead asked why our ailerons lose their effect 2 to 4° before a full-size airplane's (m7-sideslip-at-full-scale.md). The
stuck spin has the same question about its elevator, which keeps 9% of its normal effect forward of the flight's stick (m7-skid-or-roll.md, S2).

## The suspect

**In our model the elevator, rudder and ailerons only turn the section's angle.** Lower an aileron 10° and its strips act as if they flew 5 to 6° higher. So they stall 5 to 6° sooner, at the same maximum lift. Past that angle the aileron adds nothing.

**A real plain control also changes the maximum lift itself.** The flaps have this in the profile (`cl_max_increment`). The other controls have an empty table, and the profile's check refuses one.

## What's measured

**At the stall,** the NACA 0009 with plain flaps, the two reports that gave the controls' factors, their markers read by eye on an enlarged page, to about 0.01:

- [ARR L4I11f](https://ntrs.nasa.gov/citations/19930092893), figure 4(a): a whole tail, 0.30c flap.
- [ARR L5C01](https://ntrs.nasa.gov/citations/19930092894), figure 2: the section, 0.40c flap.

| Control down | 0°  | 5° | 10° | 15° | 20° | 25° | 30° |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Tail, highest C_L | 0.919 | 1.035 | 1.127 | 1.185 | 1.311 | 1.355 | 1.362 |
| at α | 17.1° | 16.3° | 15.5° | 14.5° | 14.7° | 13.8° | 14.8° |
| Tail, lowest C_L | −0.982 | −0.850 | −0.683 | −0.546 | −0.410 | −0.335 | −0.432 |
| Section, highest c_l | 1.090 | 1.155 | 1.293 | 1.317 | 1.427 | 1.523 | 1.556 |
| Section, lowest c_l | −1.153 | −0.970 | −0.782 | −0.595 | −0.374 | −0.003 | −0.253 |

- **Pushing the way the lift points, the control adds maximum lift:** 0.44 on the tail at 25°. The stall comes only 3° sooner, where our model brings it 12° sooner.
- **Pushing against it, it takes more away:** 0.65 at 25°. (The lowest C_L with the control down is the highest with it up, mirrored.)

**Past the stall,** [Gregorek, 1984](https://ntrs.nasa.gov/citations/19950021556), figure 11(a): the NACA 64-621 with a plain 0.38c aileron, up, at a Reynolds number of 5 million. 0.38c is our elevator's chord. The section is 21% thick, and ours is 9%.

| α | 0° | 10° up | 45° up |
| --- | --- | --- | --- |
| 21° | 1.21 | 1.00 | 0.45 |
| 27° | 1.02 | 0.87 | 0.96 |
| 30° | 0.97 | 0.83 | 0.89 |
| 33° | 1.05 | – | 0.73 |
| 36° | 1.12 | – | 0.59 |

- **A control still works on a stalled section,** at about a quarter of its normal strength for 10° up: −0.15, against −0.54 at α 0.
- **Nothing here covers a stalled surface with the control pushing the way the lift points.** That's the stuck spin with the stick forward. The Wichita State reports that may have it (WER-16 and WER-23) aren't on NASA's server.

## The trial rule, for the test only

**The flaps' own formula, given to the ailerons and the elevator.** The maximum lift moves by the measured amount, and the stall's angle by that over the lift slope. Past the stall it fades to nothing at 90°, as the flaps' does. **That fade has no source for these controls.**

| Change of c_l,max | 5° | 10° | 15° | 20° | 25° | 30° |
| --- | --- | --- | --- | --- | --- | --- |
| Ailerons, with the lift | 0.138 | 0.247 | 0.315 | 0.465 | 0.517 | 0.525 |
| Ailerons, against it | −0.155 | −0.351 | −0.512 | −0.672 | −0.760 | −0.646 |
| Elevator, with the lift | 0.080 | 0.212 | 0.245 | 0.363 | 0.450 | 0.478 |
| Elevator, against it | −0.177 | −0.367 | −0.549 | −0.758 | −1.072 | −0.849 |

- **The ailerons'** (0.26c) are the 0.30c tail's, times 1.186 with the lift and 1.174 against it. Those are the section's own maximum over the tail's, without a flap.
- **The elevator's** (0.38c) are 0.8 of the way from those to the 0.40c section's, as its factors are.
- **The rudder is left out.** Which way the fin's lift points changes with the sideslip, and the trial's code assumes a positive angle.

## The test, static, once

- **A, the ailerons:** 10° each way, no sideslip, α 6 to 20°, as the comparison with TN D-7149 has it: 53.3 kt, no propeller, stability axes, 13.7% of the chord. As it is, and with the rule. How many of the lowered aileron's strips are past their stall.
- **B, the elevator:** S2's sweep of the stick again, on the stuck spin's last state and in level flight at 70 kt, with the memory held. As it is, and with the rule.
- **C, the section alone:** our tail's section with the elevator 10 and 28° up, at α 15 to 42°, less the same without. Beside Gregorek's 10° up.

**Predictions:**

1. **A, as it is:** the lowered aileron's strips start to stall by α 12°, and over half are stalled at 16°.
2. **A, with the rule:** 0.030 to 0.045 at 16°, where it's 0.016 now and 0.031 is measured. At 6 to 10° it moves by under 3%.
3. **B, with the rule:** the stick's effect in the spin, from full forward to full aft, is 20 to 45% of level flight's, where it's 13.5% now. Level flight's moves by under 3%.
4. **C, as it is:** 10° up *adds* lift somewhere from 18 to 30°, the wrong way round. With the rule it takes lift away all the way, and 1.5 to 3 times the measured 0.15 at 27 and 30°, so the fade is too slow.

| Result | What follows |
| --- | --- |
| 1 and 2 hold | The missing maximum lift is why the ailerons fade early. The table at the stall goes into the second revision's proposal, for the ailerons, elevator and rudder |
| 2 fails low | Something else stalls the outer wing early, and that's looked for first |
| 3 holds | It's a candidate for the spin that won't stop. Only flights can say, and those need the revision approved first |
| 4 holds | Past the stall the flaps' fade isn't good enough for these controls, and Gregorek's numbers are the only ones there are. The proposal says how it uses them |

## As run

Once at `31b708b5`, its output committed unread (`m7-strip-runs/148-controls-at-the-stall.txt`).

**A, the ailerons,** 10° each way:

| α | As it is | Lowered strips stalled | With the rule | The full-size airplane |
| --- | --- | --- | --- | --- |
| 6 to 8° | 0.044 | 0 of 7 | 0.042 | 0.033 |
| 12° | 0.040 | 0 of 7 | 0.041 | 0.032 |
| 16° | **0.016** | 4 of 7 | **0.038** | **0.031** |
| 18° | 0.000 | 6 of 7 | 0.034 | – |
| 20° | −0.014 | 6 of 7 | 0.030 | – |

**B, the elevator's C_m over the whole stick:** in the stuck spin 0.091, which is 13.5% of level flight's 0.676. With the rule 0.193, 29% of 0.665.

**C, the tail's section, what 10° up does to c_l:**

| α | As it is | With the rule | Gregorek's section |
| --- | --- | --- | --- |
| 15 to 18° | +0.14 to +0.39 | +0.11 to −0.40 | – |
| 21° | −0.09 | −0.41 | −0.21 |
| 27 to 30° | −0.10 to −0.09 | −0.39 to −0.38 | −0.15 to −0.14 |

| Prediction | Result |
| --- | --- |
| 1. The lowered strips start to stall by 12°; over half at 16° | **Half held:** they start at 15°, and it's 4 of 7 at 16° |
| 2. With the rule, 0.030 to 0.045 at 16°; under 3% at 6 to 10° | **Held at 16°. Failed below:** it moves by 4 to 6% |
| 3. With the rule, 20 to 45% of level flight's in the spin; level flight's by under 3% | **Held:** 29%, and 1.6% |
| 4. As it is, 10° up adds lift somewhere from 18 to 30°; with the rule it never does, and takes 1.5 to 3 times too much | **Held but for one part:** with the rule it still adds lift at 15° |

- **The ailerons' early fade is explained.** With the measured maximum lift they hold to 16° as the full-size airplane's do. They're then about 1.2 times too strong there, as they already are at 6 to 12°.
- **Past the stall the rule is wrong.** Its fade is far too slow: it takes 2.6 times too much at 27 to 30°, where the model as it is takes two thirds of the measured. **So B's 29% is too high, and I don't claim it for the spin.**
- **I called lift added by an up control "the wrong way round". It isn't always:** an up control delays the stall a little, and just past it the section that's not stalled has more lift. The tail in the table gains about 1° at 10° up. Ours gains 6°.
- **For the proposal:** the table at the stall, for the ailerons, the elevator and the rudder, with a fade that ends soon after the stall. The stick forward in a spin still has no source, so nothing here can be said to cure G6.
