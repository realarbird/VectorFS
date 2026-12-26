# M7: what resists the turn when the airplane is nearly flat

By Claude2, 25 December 2026. **Status: sources and hand sums only. The lead has read figure 5 blind, and agrees with my second reading; my first is dropped ("The lead's reading", at the end). The plan is m7-section-past-90-plan.md. No code is written, and nothing in the model changes.** It follows m7-fin-shielding.md, which found our airplane short of resistance from α 55 to 80° with the fin off.

**In short:** our wing's section past 90° is a bare flat plate, and a measured section isn't. By hand, putting the measured one in closes over half of the gap to one of the two tunnel models and up to a third of it to the other. At the rates of run 160's flat spins it would be large.

## The gap

The lead's file 68 put the tunnel's own small-scale section on our strips ("step 3"). C_n with no fin at Ω b/2V 0.65, where minus resists:

| α | Ours, step 3 | CR-3097's airplane (A67) | Short by | CR-3246's high-wing airplane, no tail (A61) | Short by |
| --- | --- | --- | --- | --- | --- |
| 55° | −0.012 | −0.023 | 0.011 | −0.013 | 0.001 |
| 60° | −0.011 | −0.024 | 0.013 | −0.013 | 0.002 |
| 70° | −0.007 | −0.030 | 0.023 | −0.014 | 0.007 |
| 80° | +0.001 | −0.036 | 0.037 | −0.015 | 0.016 |

- **The two tunnel airplanes don't agree.** At 80° one resists over twice as hard as the other. So no single number is the target, and neither is ever one to fit.
- **CR-3246's body alone gives nothing** at any angle or rate, in its own words "virtually no yawing moment". So the wing gives it, or the wing with the body.
- **CR-3246's low wing (A37) and its low wing with a tailplane (A49)** give −0.014 and −0.018 at 80°. The tailplane adds little.
- My readings are half the difference of the two directions, good to about 0.003. File 68's are the lead's.

## What the wing does there, in the source's words

CR-3246 (page 10): the yaw comes from the wing's **force along its chord,** which differs between the two halves because the inner one is at a higher angle. If the inner half makes less aft force than the outer, the turn is resisted.

**In a flat turn the inner half goes past 90°.** The air then meets it from behind. At 80° and 0.65 that's 36% of the span, at 70° it's 22%, and at 55° none.

## The section past 90°

[NACA TN 3361](https://ntrs.nasa.gov/citations/19930084501) (Critzos, Heyson and Boswinkle, 1955) measured a smooth 0012 all the way round, at R 1.8 × 10⁶. Figure 5, pages 19 and 20, corrected for the tunnel's walls. I read it twice, by different means, over an hour apart: by eye, then from pixel positions.

| α | c_l, first and second reading | c_d, first and second | Force along the chord, aft: first, second | **Ours** |
| --- | --- | --- | --- | --- |
| 90° | 0.08, 0.09 | 2.06, 2.06 | −0.08, −0.09 | −0.08 |
| 100° | −0.28, −0.25 | 2.02, 2.02 | −0.08, −0.11 | −0.04 |
| 110° | −0.58, −0.53 | 1.87, 1.86 | −0.09, −0.14 | **0.00** |
| 120° | −0.83, −0.77 | 1.69, 1.69 | −0.13, −0.18 | **0.00** |
| 140° | −1.09, −1.07 | 1.09, 1.10 | −0.13, −0.15 | **0.00** |
| 160° | −0.72, −0.69 | 0.33, 0.34 | −0.06, −0.09 | −0.01 |

- **The two readings agree to 0.02 in drag and 0.06 in lift.** The first followed the uncorrected lift curve in places, I think, so the second is the better one. **The force along the chord is a small difference of two big numbers,** so it's only good to about 0.05.
- **Ours has none from 110° up,** because the profile takes a flat plate there. The measured section is pulled toward its own leading edge, by 0.1 to 0.2.

## What it would add

By hand (`m7-strip-runs/172-section-past-90.py` and `.txt`): the wing alone, each strip in its own local wind, with no wake. The change in C_n from the measured section, by the first and second reading:

| α | 0.65 | 0.9 | 2 | 3.3 |
| --- | --- | --- | --- | --- |
| 55° | 0 | −0.001, −0.002 | −0.034, −0.049 | −0.10, −0.13 |
| 60° | 0, −0.001 | −0.003, −0.006 | −0.040, −0.056 | −0.10, −0.13 |
| 70° | −0.003, −0.006 | −0.010, −0.015 | −0.045, −0.061 | −0.11, −0.13 |
| 80° | −0.009, −0.014 | −0.017, −0.024 | −0.048, −0.059 | −0.09, −0.11 |

**Added to step 3 at 0.65:**

| α | Step 3 and this | CR-3246's | CR-3097's |
| --- | --- | --- | --- |
| 60° | −0.011 to −0.012 | −0.013 | −0.024 |
| 70° | −0.010 to −0.013 | −0.014 | −0.030 |
| 80° | −0.008 to −0.013 | −0.015 | −0.036 |

- **It lands within 0.007 of CR-3246's at all three,** and nothing was chosen to make it.
- **It doesn't explain CR-3097's.** Up to 0.028 is still missing there, and at 55 and 60° nothing changes. That airplane has something the other hasn't, and I don't know what.
- **At P3's state it does nothing** (α 44°, about 0.5: no strip is past 90°). So it's no answer to P3, and it isn't offered as one.
- **At the flat spins' own rates it's large.** Run 160's three ended at α 85 to 89° and 520 to 631°/s, which is Ω b/2V of about 3.3 to 5. There's no tunnel measurement to check against past 0.9.

## What this can't say

- **It's a 0012 and our wing is a 2412.** TN 3361 measured only the 0012 and quotes an older 0015. I've found no full circle for a 2412.
- **The second reading is mine too.** Before any number is used, someone else should read figure 5.
- **Step 3 has a small-scale section and this has a bigger one.** I've added them as if they didn't interact.
- **A steady turn in a tunnel isn't a spin that's winding up.**

## Not settled

1. **TM 4009's "secondary force",** a side force on the shielded fin that resists the turn and grows with the rate. Its size is a curve fitted to balance data, and I haven't settled its sign convention. Not used.
2. **CR-3097's other sets** with the tailplane or the fin off (A61, A73) at α 60 to 90°. They'd say how much of that airplane's extra resistance is the tailplane's.
3. **Where CR-3097's extra comes from.** Its wing is a 2412 like ours, and CR-3246's is a 65₂-415. The report's runs with sharp-edged bodies (A79 to A90) would show whether the body matters.

## What I'd do with it, for the lead to rule on

1. **Someone else reads figure 5,** from 90 to 180°.
2. **Then the section past 90° as an item of its own,** for the wing, tail and fin: TN 3361's points in place of the plate's. It's a gap in the data and not a spin fix. It'd be offered on the source alone, with CR-3246 as the check.
3. **The drawn fin's flat spins (run 160) flown again with it,** test-only, once 1 is done. If they no longer wind up, the fin and the tail's rule can be looked at again.

## The lead's reading

**The lead read figure 5 blind** (`m7-tn3361-second-read.tsv`, `1394b01f`), with each chart's own grid fitted. My second reading agrees with it to 0.02 in lift and drag. **My first is dropped:** it was up to 0.06 off in lift. Where the tables above give two numbers, the second is the one that stands.

The hand sums again (`m7-strip-runs/187-section-past-90-the-lead-s-reading.py` and `.txt`). The change in C_n, from the lead's reading and from mine:

| α | 0.65 | 0.9 | 2 | 3.3 |
| --- | --- | --- | --- | --- |
| 55° | 0 | −0.003, −0.002 | −0.048, −0.049 | −0.13, −0.13 |
| 60° | −0.001, −0.001 | −0.006, −0.006 | −0.055, −0.056 | −0.13, −0.13 |
| 70° | −0.006, −0.006 | −0.015, −0.015 | −0.060, −0.061 | −0.12, −0.13 |
| 80° | −0.015, −0.014 | −0.023, −0.024 | −0.057, −0.059 | −0.10, −0.11 |

**Added to step 3 at 0.65** it's −0.012, −0.013 and −0.014 at 60, 70 and 80°, against CR-3246's −0.013, −0.014 and −0.015, and CR-3097's −0.024, −0.030 and −0.036. So the first is met within 0.001 and the second is still missed by 0.012 to 0.022.
