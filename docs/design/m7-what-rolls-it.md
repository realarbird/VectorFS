# M7: what rolls our airplane over in the first three seconds

By Claude2, 26 December 2026, by the lead's order. **Status: the plan, the readings, the predictions and what would show the lead wrong, all written before any code or run.** Static loads on states already flown, reported only. Nothing in the model changes.

**The question.** 2.5 s after the rudder goes in, in entry 44a, the F 172N had 27° of sideslip and 12° of bank. Ours has 7.9° and 37.5°. The second profile revision's weaker fin made the idle entries spin (m7-strip-profile-revision-2.md, "One change at a time"),
and the lead's idea is that **our wing drops too easily, and a strong fin was only hiding it.** If so, the fin's fade isn't what's wrong. Two parts: which part of the airplane rolls it, and whether that part rolls it harder than anything measured.

## Part 1: which part rolls it

**The two entries,** by the second script, on the revision as it is: **44a** (75% power) and **40a,** the first idle entry in the report's own order. Both have flaps up and left rudder. Each has to repeat run 213's text, or it's void. Each is stopped every 0.1 s from the rudder's
start to 3.0 s, and the loads worked out there with the wake's memory held at the flight's.

**How the roll is split.** m7-skid-or-roll.md's K1 took each part out alone, and past the stall what was left over was bigger than any part. So the stall gets its own row, and the rest is split on a wing that doesn't have it:
- **The engine's torque** on the airframe. K1 left it out by mistake.
- **The straight wing:** the same airplane at the same state, but its wing's sections never stall. They're the real ones to 10° each way. From there the lift goes straight on at the section's own slope, to 45°, the drag stays, and the ailerons don't change the
  maximum lift. On it, each part's share is the total less the total without it: the ailerons, the rudder, the roll rate, the yaw rate, the sideslip and the propeller. What's left over is printed.
- **The stall:** the real total less the straight wing's. It's everything the wing loses by leaving its straight line, on whichever side.

These add up to the whole by their making. **Each is then added up over time** as the roll rate it would have given by itself, in °/s toward the turn, after 1, 2 and 3 s. A part that ends above zero is a push. Its share is its part of all the pushes together.

## Part 2: is it more than what's measured

**The roll from sideslip:** ours on the revision, beside the full-size tunnel's to α 18° (NASA TN D-7149) and CR-3201's small model from there. The tests exist (m7-sideslip-at-full-scale.md).

**The roll from turning.** TN D-7149 didn't measure it. **[NASA CR-3097](https://ntrs.nasa.gov/citations/19790021974)'s model has the 172's shape, and it turned about the wind at α 8 to 25° too.** I left those out in m7-strip-rotary-balance.md, since the axis was 99 cm ahead of the
center of gravity. That only gives the airplane a sideslip of 1.3 and 2.0° at these two rates, from the side it turns away from, so ours gets the same. C_l from its figure A2, by eye, once, to about 0.003, the half difference between the two directions. Plus pushes the turn on:

| α | 8° | 10° | 12° | 14° | 16° | 18° | 20° | 25° |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Ω b/2V 0.12 | −0.049 | −0.039 | −0.015 | 0.000 | **+0.016** | +0.010 | +0.005 | 0.000 |
| Ω b/2V 0.19 | −0.063 | −0.038 | −0.025 | −0.013 | **+0.007** | +0.008 | +0.007 | +0.001 |

- **So a real shape does drop a wing by itself,** from 16 to 20° there. CR-3246's airplanes do the same, up to 25° (its page 10): "caused by asymmetric stalling of the rotating wing".
- **It's at a Reynolds number of 119,000,** where the wing stalls near 10° and gently. A full-size one stalls near 16° and loses more lift, so it may drop harder. So ours at full size can't be judged against this table directly.
- **The test that can be judged:** our strips with the tunnel's own section (m7-wing-in-the-turn.md's step 3, NACA Report 586 at that scale). If the strip method drops a wing too easily, it shows there.

## What each result means, fixed now

| Result | What follows |
| --- | --- |
| **The stall gives under a quarter of 40a's push by 3 s** | **The lead's idea is wrong for the idle entries.** The wing's drop isn't what the strong fin was hiding |
| The stall gives half or more in both, and with the tunnel's section ours pushes harder than the tunnel's strongest (+0.016 and +0.008) by over 0.010 at either rate | The lead is right, and it's the method: it drops a wing too easily |
| The stall gives half or more in both, and with the tunnel's section ours is within 0.010 of the strongest | The wing is what rolls it, and not too easily by anything measured. What's left to doubt is the full-size section's own stall, and the fade stands as what lets the wing go |
| Anything between | It's said as it is, and nothing is concluded |
| **The sideslip gives under a quarter of the push in both** | **"Ours turns that sideslip into a roll" is wrong** |

## My predictions

I know K1 (44a before the revision), D1's lost roll damping, and the sideslip runs, so these aren't blind.

1. **44a:** the stall is the biggest push by 3 s, at over half. The yaw rate is second, and the sideslip gives under a fifth.
2. **40a:** the rudder goes in at α 10.6° here, before the stall. To 1.5 s the yaw rate is the biggest push. By 3 s it's the stall, at a third to a half.
3. **The torque** gives 44a a tenth to a quarter by 3 s, and 40a nothing. The propeller's own part is under a tenth in both.
4. **The roll from sideslip** is still under half of the full-size tunnel's from α 12 to 18°. So correcting it would roll ours over sooner, and not later.
5. **Turning, ours at full size:** damped to about 15°, pushing from 16 to 22°, by +0.02 to +0.04 at its strongest.
6. **Turning, with the tunnel's section:** within 0.012 of the table at 12 of the 16 points, and the strongest push between +0.005 and +0.025.

**What it can't say:** two entries are two entries. The split depends on what's called straight. And no full-size airplane has been measured turning at the stall, that I've found.
