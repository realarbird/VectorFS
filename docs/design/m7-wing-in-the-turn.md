# M7: why our wing drives the turn

The lead, 23 December 2026. **Status: a diagnosis, and a test of it with its predictions written first.** Test-only; it gates nothing.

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
