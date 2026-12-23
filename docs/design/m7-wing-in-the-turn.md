# M7: why our wing drives the turn

The lead, 23 December 2026. **Status: run and read, for review.** Each part's predictions were committed first (`25a57030`, `2432cfe0`), then its outputs unread (`b3f65c41`, `6fb7f395`). Files 72 to 74 were chosen after those were read, and say so. Test-only; it gates nothing.

**In short:**
- **Given the tunnel's own wing, our strips resist the turn as NASA's airplane does,** from 40 to 60°. Most of what closes the gap is the tunnel's small scale, which a full-size airplane doesn't have. So the tunnel's yaw there isn't a target for ours.
- **Our wing lacks two things that a full-size one has:** a pull along the chord deep in the stall, and the twist.
- **With both, and the proposed drag, all 20 test spins leave the stall.** As it is, 6 never do. With the drag alone, 10 never do.
- **The twist does most of it.** We still have no source for the 172's own.

NASA's rotary balance airplane (CR-3097) resists being turned past the stall, and our strips don't. The fuselage isn't the reason (m7-fuselage-crossflow.md). With the fin off, the tunnel's C_n is −0.018 at α 50° and Ω b/2V 0.65,
and ours is +0.022, all of it the wing's. This note finds which strips do it, then asks whether they're wrong or the tunnel's wing is different.

## Which strips

`66-wing-yaw-by-strip.txt`, with the proposed drag ("let go"). At α 50° and Ω b/2V 0.65, turning clockwise:

| Part of the wing | Its own angle of attack | C_n |
| --- | --- | --- |
| The outer wing's last four strips | 10 to 21° | **+0.0139** |
| The rest of the outer wing | 23 to 49° | −0.0006 |
| The inner wing | 51 to 81° | **+0.0082** |

- **The outer tip still flies.** Its angle of attack is 10 to 21° there, near the section's best lift, and a flying section pulls forward along its chord by up to 0.40. That pull drives the turn.
- **The inner wing drives it too,** though its force along its own chord is nearly zero. The chord is set 2° nose up on the airplane, so a force square to it leans aft, and the inner wing carries more of it than the outer one.

## Why the tunnel's wing differs

CR-3097's wing has our section, the NACA 2412. Three things differ:

1. **Its scale.** Its Reynolds number is 119,000, against about 3 million in flight. **NACA Report 586 measured the 2412 itself at both** (figure 6, NTRS 19930091662), to an angle of about 27°. Its lift, read by eye once, to about 0.02:

   | | 8.9° | Peak | 13° | 17° | 20 to 21° | 27° |
   | --- | --- | --- | --- | --- | --- | --- |
   | At 0.08 and 0.17 million | 0.97 | 1.01 at 10.6° | 0.97 | 0.89 | 0.83 | 0.82 |
   | At 3.1 million | 1.09 | 1.60 at 16° | 1.45 | 1.45 | 1.33 at 19.8° | 1.00 |

   The tunnel's tip has stalled where ours is at its best.
2. **Its twist.** +1.5° at the root and −1.5° at the tip. Ours is +2° at both.
3. **Its force along the chord, deep in the stall.** The two sections measured there pull forward: the 4412 by 0.06 to 0.09 and the 0012 by up to 0.08, from 60 to 90° (m7-strip-profile-changes.md's table). Viterna-Corrigan's goes to zero. I called
   that agreement within 0.09 good enough. The inner wing works at just those angles, so it may not be.

**Only the first is the tunnel's own.** The second and third would be faults of ours at full scale too.

## The test

The rotary balance again, changing our wing toward the tunnel's one step at a time. Each step keeps the ones before it.

| Step | What changes |
| --- | --- |
| 0 | The proposed drag: known already (`64-rotary-balance-let-go.txt`) |
| 1 | The deep stall's pull. The 2412's camber is halfway between the two sections', so I take their mean: −0.025 at 45°, −0.05 at 60°, −0.08 at 72.5°, and the 0012's −0.08 at 90°. Straight lines between, from −0.02 at 26°, and back to the table's own by 110°. The force square to the chord stands |
| 2 | The tunnel's twist: +1.5° at the root to −1.5° at the tip |
| 3 | The tunnel's scale: Report 586's low lift to 27°, and CR-3246's figure 9 for the force along the chord (another light airplane's wing, in the same tunnel at 128,000): −0.13 at the peak, 0 at 14.5°, +0.045 at 16°, +0.056 at 20°, +0.055 at 27°, +0.043 at 30°, +0.037 at 35°. From 27 to 45° the force square to the chord runs straight to ours |

**Step 3 is a check on the method. It isn't a proposal:** a full-size wing doesn't stall at 10°.

### Predictions

C_n with no fin at Ω b/2V 0.65. I've read step 0 and the tunnel's, and worked the rest out by hand from the strips' table.

| α | Step 0 | Step 1 | Step 2 | Step 3 | The tunnel |
| --- | --- | --- | --- | --- | --- |
| 40° | +0.030 | +0.023 | +0.021 | 0.000 | −0.010 |
| 50° | +0.022 | +0.013 | +0.010 | −0.005 | −0.018 |
| 60° | +0.010 | −0.001 | −0.004 | −0.013 | −0.024 |
| 70° | +0.007 | −0.005 | −0.008 | −0.012 | −0.030 |

1. Each step lands within 0.006 of these.
2. So step 3 has the tunnel's sign from 50 to 70°, and still falls short of its size, by 0.007 to 0.02.
3. C_N not turning at α 30° falls from 1.39 to within 0.12 of the tunnel's 1.03 at step 3. At 60° and over it stays 0.3 to 0.5 too high, because a finite wing carries less than its section when stalled.

### What the answers would mean

| Result at step 3, Ω b/2V 0.45 and 0.65, α 40 to 60° | What follows |
| --- | --- |
| C_n with no fin is within 0.010 of the tunnel's | The strip method is sound. The gap was the wing's data, and most of what step 3 closes is the tunnel's scale. **So the tunnel's C_n isn't a target for a full-size airplane** |
| The tunnel's sign, but further off than 0.010 | The same in part. Something else also resists, and this note can't say what |
| Still driving the turn | The strips themselves are wrong here, whatever their data. That's a finding against the method for spins |

Steps 1 and 2 are the candidates for the profile. The spins are flown with those two and the new drag after this, with their own predictions first.

## The result

`68-toward-the-tunnels-wing.txt`; the code is `67-wing-in-the-turn.patch`, on no branch. Step 0 repeats file 64 digit for digit.

C_n with no fin:

| α | Ω b/2V | Step 0 | Step 1, the deep pull | Step 2, the twist | Step 3, the scale | The tunnel | Off by |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 40° | 0.45 | +0.023 | +0.020 | +0.022 | −0.006 | −0.007 | 0.001 |
| 50° | 0.45 | +0.010 | +0.004 | +0.005 | −0.010 | −0.012 | 0.002 |
| 55° | 0.45 | +0.007 | 0.000 | 0.000 | −0.011 | −0.013 | 0.002 |
| 60° | 0.45 | +0.007 | 0.000 | −0.002 | −0.009 | −0.014 | 0.005 |
| 40° | 0.65 | +0.030 | +0.024 | +0.019 | −0.003 | −0.010 | 0.007 |
| 50° | 0.65 | +0.022 | +0.014 | +0.015 | −0.011 | −0.018 | 0.007 |
| 55° | 0.65 | +0.015 | +0.007 | +0.008 | −0.012 | −0.023 | **0.011** |
| 60° | 0.65 | +0.010 | +0.003 | +0.002 | −0.011 | −0.024 | **0.013** |
| 70° | 0.65 | +0.007 | +0.003 | +0.001 | −0.007 | −0.030 | 0.023 |
| 80° | 0.65 | +0.002 | +0.004 | +0.002 | +0.001 | −0.036 | 0.037 |

| Prediction | Held? |
| --- | --- |
| 1. Each step within 0.006 of the table | **Nine of 12.** Step 1 at 70°, and step 2 at 60 and 70°, resist less than I said |
| 2. Step 3 has the tunnel's sign from 50 to 70°, short by 0.007 to 0.02 | **The sign, yes.** Short by 0.007, 0.013 and 0.023 |
| 3. C_N at α 30° within 0.12 of the tunnel's; 0.3 to 0.5 too high from 60° | **The first, yes** (1.12 against 1.03). From 60° it's 0.59 to 0.66 too high, so no |

**The rule's second row applies, narrowly.** Six of the eight points from 40 to 60° are within 0.010 and two are just outside. The sign is right in all eight. So:

1. **The strip method carries the turn's yaw, given the right section data.** The wing's scale alone moves C_n by −0.008 to −0.028 there.
2. **The tunnel's C_n isn't a target for our airplane** from 40 to 60°. Its outer wing has stalled where a full-size one still flies. What a full-size airplane does there, no measurement I've found says.
3. **Something else resists as the airplane gets flatter,** and by 80° it's nearly all of the tunnel's yaw. It isn't the wing's data. CR-3246's airplane shows only a third as much there, so it may belong to this
   airplane's body. That's not settled, and it doesn't have to be for the steeper spins.
4. **Step 1 helps in proportion to the angle:** it takes 0.004 to 0.008 off the drive from 40 to 60°. **The twist helps at 40° and under,** and hardly at all from 50°.

**One thing about the method.** A stalled strip's circulation is held at its section's best lift (m7-strip-b.md), not at what it really carries. So step 3's lower peak also cuts the downwash by about a third, and C_N rises 5% at 90°, where the section
didn't change. It's part of what step 3 moves. I haven't separated it.

**A second gap, not in yaw.** Turning at 0.85, the tunnel's airplane pitches nose down harder than ours: C_m −1.27 against −0.96 at 50° (step 1), −1.43 against −1.09 at 60°. A harder nose-down moment steepens a spin and helps end it. No step here moves it much, and nobody
has looked for its cause yet. It's the next thing to look at.

## The spins with the two candidates

The same flights as m7-spins-let-go.md's parts A and B, with the new drag, step 1's pull and step 2's twist, all at full scale. The harness and its rules don't change. Only the wing does.

**Predictions, before the run:**
1. **Part A:** unchanged flights equal run 01's to the bit. Of the six, 0 to 2 stop by 40 s. The rest end at α 40 to 58°, turning 10 to 35% slower than unchanged.
2. 44a and 48a still stop, within 3 s of when they did.
3. **Part B:** 5 to 10 of the 20 don't stop (6 as it is, 10 with the drag alone).
4. The ends that match the F 172N's are 8 to 11 (8 as it is, 9 with the drag alone).

I expect less than the pitch gap would need: on the rotary balance the whole airplane still drives the turn at 50° (+0.007).

| Result | What follows |
| --- | --- |
| Fewer than 6 of the 20 don't stop | The three go into the profile's revision together, for review |
| 6 to 10 | They stand on their sources. They don't fix the spins, and the pitch gap is next |
| More than 10 | A finding against them. They wait for the pitch gap's cause |

### The result

`70-spins-three-switched.txt` and `71-spins-three-entries.txt`; the code is `69-spins-three.patch`, on no branch. The unchanged flights equal run 01's to the bit, all eight.

| Prediction | Held? |
| --- | --- |
| 1. Of the six, 0 to 2 stop by 40 s; the rest end at α 40 to 58° | **No, it's better.** Four stop, switched at 0 s or at 10 s. The other two end at α −1 to −3°, out of the stall |
| 2. 44a and 48a still stop, within 3 s of when they did | **No.** By the rule neither stops in 40 s, though both are out of the stall by 2 s |
| 3. 5 to 10 of the 20 don't stop | **Yes: 9** |
| 4. 8 to 11 end as the F 172N's did | **Yes: 8** |

**By the table, the second row applies:** the three stand on their sources, and by the stop rule they don't fix the spins.

### What the stop rule doesn't see

The rule counts a spin as stopped when the turn stays under 15°/s for a second. I looked at the nine that don't stop, and they aren't spinning. So I measured something else, **chosen after reading the result:** when α goes under 15° and stays there
(`72-out-of-the-stall.txt`, `74-without-each.txt`).

| The wing | Never leave the stall | Don't stop, by the rule | End as the F 172N's did |
| --- | --- | --- | --- |
| As it is | 6 of 20 | 6 | 8 |
| The drag alone | 10 | 10 | 9 |
| **The drag, the pull and the twist** | **0** | 9 | 8 |
| The drag and the pull, no twist | 2 | 2 | 11 |
| The drag and the twist, no pull | 4 | 10 | 8 |
| **The twist alone** | **0** | 1 | **12** |

- **Eight of the nine are the entries with the flaps up.** They leave the stall within 3 s and dive at about 225 kt. The ninth, 47a, leaves it at 19 s, and the harness ends at 20.
- **The harness itself keeps them turning.** Its recovery puts full rudder back in whenever the turn passes 15°/s, and at that speed full rudder swings the airplane past 15° the other way. With the rudder centered once α has been under 15° for a second, **all eight stop, 3.9 to
  6.5 s after the recovery began** (`73-rudder-centered.txt`).

*Added late on 23 December:* the 172's own twist now has a source, and it's all in the outer wing. Flown with that shape (m7-wing-twist.md), all 20 still leave the stall, but 8 end as the F 172N's did, not 12, and all eight idle entries spin.

### What it shows

1. **The twist is the change that matters most.** Alone it frees all 20 within half a second, and more of them end as the F 172N's did than with any other version. The wing used here is NASA's, +1.5° at the root and −1.5° at the tip. It also sits 2° lower on average than ours, and I haven't separated that from the twist.
2. **The drag and the pull aren't needed for the spins.** They're proposed because they're measured and ours are estimates. Neither should go in without the twist: without it, 2 of the 20 never leave the stall.
3. **The spins still start too easily.** The F 172N didn't spin from any of the eight idle entries. With the three, all eight do. With the twist alone, or with the drag and the pull, five do. Nothing here explains the rest.
4. **D4's caution holds:** some of these entries are close to a coin flip, so a count of 2 or 4 can move with small changes. Six to none is not that.
5. **The pitch gap above is still open.** The spins end without it.

## What I propose, for review

1. **One revision of the profile with all three,** once the twist has a source or a ruling (m7-strip-profile-changes.md, questions 2, 3 and 5).
2. **The stop rule isn't changed here.** I'd ask whether a recovery should center the rudder once the airplane is out of the stall. That's the harness's rule and needs its own review. *Added late on 23 December:* with the manual's stabilizer as well, all 20 stop with the harness as it is (m7-wing-twist.md), so this question can wait.
3. **The tunnel's C_n stays a check on the method,** with the tunnel's own wing, and isn't used as a target for the full-size airplane.
