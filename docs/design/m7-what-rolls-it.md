# M7: what rolls our airplane over in the first three seconds

By Claude2, 26 December 2026, by the lead's order. **Status: run once (236 to 239), written up, not reviewed.** Static loads on states already flown, reported only. Nothing in the model changes. The plan, the readings, the predictions and what would show the lead wrong were pushed at `e07bec8b`, before any run.

## In short

- **By the rule fixed beforehand, the lead's idea is wrong for the idle entries.** The stall gives 22% of 40a's push by 3 s, and the line was a quarter. The yaw rate gives 41% and the sideslip 36%.
- **That's close to the line, and it depends on stopping at 3 s.** The wing only starts to let go at 2.6 s. On the last reading alone the stall is 58% of the push. So the skid comes first and the wing's drop after it, which is the order the lead's idea needs the other way round.
- **44a is in between.** The stall gives 42% by 3 s and the yaw rate 39%. The torque leads for the first second.
- **Nothing measured says our wing drops too easily.** With the tunnel's own section, our strips push a turn on a third as hard as the tunnel's model did: +0.005 against +0.016.
- **Our roll from sideslip is too weak, not too strong:** 0.32 of the full-size airplane's at α 16° and 0.16 at 18°. Correcting it would roll ours over sooner.
- **So the F 172N's 27° of sideslip with 12° of bank isn't explained by this.** Each measured correction I have would add to our bank.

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

## As run (236 to 239)

Both entries repeated run 213's text.

**Two things in the plan to know about:**
- It says 40a's rudder goes in at α 10.6°. It's 11.5°, as run 213 has it. I misread it. No rule used it.
- Before any run, my own test showed the straight wing's first definition was up to 8% short of the real lift at 3 to 10°. The plan was changed to the one above, the real section to 10°. The commit with the plan and the next one, `bd453050`, went out with that test
  still failing. It passes from `d7e5445e`, which is what flew.

**What each part would have given by itself,** in °/s toward the turn, and its share of the pushes:

| | 44a, 1 s | 44a, 2 s | 44a, 3 s | 40a, 1 s | 40a, 2 s | 40a, 3 s |
| --- | --- | --- | --- | --- | --- | --- |
| The stall | +3.1, 14% | +50.0, 42% | **+143.8, 42%** | +0.2, 6% | +2.4, 7% | **+27.9, 22%** |
| The yaw rate | +6.0, 26% | +34.4, 29% | +134.1, 39% | +2.6, 72% | +19.3, 56% | +51.8, 41% |
| The sideslip | −0.8 | +6.1, 5% | +21.8, 6% | +0.8, 23% | +12.7, 37% | +45.4, 36% |
| The torque | +13.6, 59% | +27.2, 23% | +40.9, 12% | 0 | 0 | 0 |
| The propeller | −0.6 | −1.8 | −2.0 | 0 | 0 | 0 |
| The ailerons | −16.7 | −62.9 | −125.9 | −0.4 | −23.3 | −69.7 |
| The rudder | −1.3 | −5.7 | −9.1 | −1.2 | −5.2 | −10.0 |
| The roll rate | −2.1 | −31.2 | −160.4 | −1.2 | −4.7 | −25.0 |
| Left over | +0.3 | +1.3 | +1.2 | −0.2 | −1.2 | −3.8 |
| **All of it** | +1.6 | +17.4 | +44.6 | +0.7 | +0.1 | +16.5 |
| **The airplane's own change** | +1.8 | +18.4 | +44.5 | +0.8 | +0.4 | +16.4 |

- **The parts add up to the flight** within 1°/s, and what's left over is small now. K1's was as big as any part.
- **The stall's row isn't only one wing dropping.** It also holds the damping and the aileron that a stalled wing loses, both of which the straight wing keeps in full. So it's the most the drop can be, not the least.

**The roll from turning,** the strongest push between α 8 and 25° (run 237):

| | CR-3097 | Ours, with its section | Ours, full size |
| --- | --- | --- | --- |
| Ω b/2V 0.12 | +0.016 | +0.005 | +0.021 |
| Ω b/2V 0.19 | +0.008 | +0.003 | +0.011 |

With its section, ours is within 0.012 of the table at 14 of 16 points. Both misses are at the peak or beside it: α 16° at both rates, by 0.016 and 0.014, and ours is the lower. Our full-size wing is damped to α 17° and pushes from 18°.

**The roll from sideslip,** C_l per degree × 10,000 (runs 238 and 239):

| α | 8° | 12° | 16° | 18° | 18° | 20° | 25° |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Measured | −13 | −17 | −21 | −26 | −25 | −25 | −25 |
| Ours | −10 | −9 | −7 | −4 | −6 | −4 | −9 |
| From | full size | full size | full size | full size | small model | small model | small model |

## By the table

| Row | 40a | 44a | |
| --- | --- | --- | --- |
| The stall under a quarter by 3 s | 22% | | **Met: the lead's idea is wrong for the idle entries** |
| Half or more in both, and over the tunnel by 0.010 | 22% | 42% | Not met. It's also under the tunnel, by 0.011 and 0.005 |
| Half or more in both, and within 0.010 | 22% | 42% | Not met |
| Anything between | | 42% | **44a: nothing is concluded** |
| The sideslip under a quarter in both | 36% | 6% | Not met. It holds for 44a only |

**The predictions:**

| | | |
| --- | --- | --- |
| 1 | 44a: the stall first, at over half; the yaw rate second; the sideslip under a fifth | **Failed in part:** first, but at 42%. The rest held |
| 2 | 40a: the yaw rate first to 1.5 s, the stall first by 3 s at a third to a half | **Failed in part:** the stall is third, at 22% |
| 3 | The torque a tenth to a quarter in 44a, nothing in 40a, the propeller under a tenth | Held |
| 4 | Our roll from sideslip under half the full-size one from 12 to 18° | **Failed at 12°,** by a little: 0.52. Held at 16 and 18° |
| 5 | Full size: damped to 15°, pushing 16 to 22°, by +0.02 to +0.04 | **Failed:** it pushes from 18° to past 25°, and by +0.011 at the faster turn |
| 6 | With the tunnel's section: within 0.012 at 12 of 16, the strongest push +0.005 to +0.025 | **Failed in part:** 14 of 16, but the strongest is +0.0049 |

**What I take from it, which isn't a rule fixed beforehand:** in the idle entry the airplane yaws and skids for two and a half seconds with its wing whole, and has 13° of sideslip when the wing lets go. So the fade isn't uncovering a wing that drops too easily. It lets the
skid grow until one wing stalls. Whether a real 172's wing would hold at that angle and that sideslip, I can't say from anything here.
