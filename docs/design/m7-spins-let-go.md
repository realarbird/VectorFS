# M7: the spins that don't stop, flown with the revised drag

The lead, 23 December 2026. **Status: flown once, for review.** The predictions were committed first (`d19008d9`), then the outputs unread (`921f73f5`). An
exploration, test-only and reported only. It gates nothing.

**In short: the new drag alone makes the spins worse.** None of the six stops, and from the start 10 of the 20 entries don't stop, where 6 didn't. It shouldn't go into the
profile alone.

m7-strip-profile-changes.md proposes a new drag past the wing's stall ("let go"), and says no spin was flown with it. This flies them, so that the review
has the answer beside the proposal. It uses Claude2's harness (m7-stall-spin-diagnosis.md, D6) and doesn't change it.

**Nothing here tunes the drag.** Its two numbers, −0.02 at 26°, came from the NACA 4412's measured curves. They don't move, whatever these flights do.

**Corrected later the same day: the fuselage isn't what's missing.** NASA's own fuselage, tested alone, gives no yaw when it turns (m7-fuselage-crossflow.md). Our wing drives
the turn where NASA's resists it. So items 3 and 5 of "What it shows", and items 1, 3 and 4 of the proposal, name the wrong part. The flights and their numbers stand.
m7-wing-in-the-turn.md flies them again with the wing's twist and the pull deep in the stall, and all 20 leave the stall.

## What is flown

The aircraft is D6's copy of the F 172N. Only the wing's drag between 20.5 and 90° differs. "Stopped" is the harness's rule: under 15°/s for 1 s.

**A. The drag switched in the recovery.** D4 found entries close to a coin flip, so a changed entry could end differently by luck. Part A takes that out: run 01's own entry is flown as it
was, and the drag changes only after it.
- The six that don't stop: 44b, 45a, 46a, 46b, 47a, 48b. Three continuations each, to 40 s after the recovery's start: unchanged, switched at the recovery's start,
  and switched 10 s into it, when the spin is flat.
- 44a and 48a, which do stop: unchanged, and switched at the start.
- **The check on the method:** the unchanged continuation must equal run 01's flight to the bit for as long as that one lasted. If it doesn't, nothing is read.

**B. All 20 entries from the start** with the new drag, beside run 01's.

**C. The rotary balance** (m7-strip-rotary-balance.md) with the new drag, by the same test as its first two runs.

## Predictions

I've read D6's output, run 01's and both rotary balance runs. I haven't evaluated the new drag in any turning state.

1. **Unchanged,** none of the six stops by 40 s.
2. **Switched at the recovery's start,** 3 to 5 of the six stop within 20 s.
3. **Switched at 10 s,** 2 to 5 of the six stop by 40 s.
4. **Any that don't stop** end steeper and slower than unchanged at the same time: α 40 to 65° (it's 70 to 79°), and turning at least 15% slower.
5. **44a and 48a** still stop, within 2 s of when they did.
6. **All eight idle entries still spin.** The F 172N's didn't. The new drag acts on the dropped wing at 27 to 30°, where more drag pulls the nose into the turn.
7. **From the start, 1 to 4 of the 20 don't stop** (it's 6). The entries that end as the F 172N's did stay within 2 of today's 8.
8. **On the rotary balance** at Ω b/2V 0.85:
   - the whole C_n at α 70° is −0.010 to −0.020 (it's +0.008, and the tunnel's is −0.057);
   - at every α from 30 to 80° the wing's C_n lies between the first two runs', within 0.003;
   - C_N is 3 to 8% over the first run's from 50 to 80°.

## What the answers would mean

| Result | What follows |
| --- | --- |
| 2, 3 and 7 as predicted | The estimated drag is part of why they don't stop. The proposal stands on its source, as before, and the fuselage's note goes on |
| All six stop both ways, and all 20 from the start | The same. The fuselage's note still goes on, since the rotary balance needs it. It isn't evidence about the real airplane |
| None of the six stops | The drag isn't what holds them. The fuselage, then the tailplane's shielding of the fin, are next. The proposal still stands on its source |
| 44a or 48a no longer stops, or more than 6 of the 20 don't | A finding against the change. It goes to Antigravity before the proposal is decided |
| The unchanged flights differ from run 01's | A fault in the method. Nothing else is read |

## Results

The outputs are 62, 63 and 64 in `m7-strip-runs/`. The code is `61-spins-let-go.patch`, on `d19008d9` merged with `54fb289a`, and is on no branch. The unchanged flights equal run 01's
to the bit, all eight of them, so the method holds.

**A. None of the six stops.** They leave the flat spin for a steeper one and stay there. Switching at 0 s or at 10 s ends in the same spin.

| At 40 s | As it is: α, turn, EAS | With the new drag | Ω b/2V: as it is, new |
| --- | --- | --- | --- |
| 44b, 48b | 70.5°, 218°/s, 41 kt | 47.0°, 192°/s, 55 kt | 0.99, 0.65 |
| 45a | 73.9°, 221°/s, 40 kt | 53.0°, 175°/s, 50 kt | 1.04, 0.65 |
| 46a | 74.3°, 222°/s, 39 kt | 58.2°, 172°/s, 45 kt | 1.06, 0.71 |
| 46b | 73.6°, 231°/s, 39 kt | 56.7°, 179°/s, 46 kt | 1.12, 0.73 |
| 47a | 74.3°, 221°/s, 39 kt | 60.4°, 173°/s, 44 kt | 1.06, 0.74 |

Ω b/2V is worked out with the EAS.

**B. From the start, 10 of the 20 don't stop.** Five that did stop no longer do (40a, 41a, 41b, 44a, 45b), and one that didn't now does (48b). Three of the five are idle entries, which
the F 172N didn't even spin from. Those that still stop take longer: 4.1 to 8.5 s, but for 49b, where 1.3 to 2.2 s was
usual.

**C. The rotary balance,** at Ω b/2V 0.85 (run 1 is as it is, run 2 the 0012's):

| α | The wing's C_n: run 1, run 2, new | The whole C_n: run 1, run 2, new, tunnel |
| --- | --- | --- |
| 40° | +0.022, +0.019, +0.025 | +0.012, +0.009, +0.015, −0.030 |
| 50° | +0.037, +0.020, +0.030 | +0.025, +0.008, +0.018, −0.040 |
| 60° | +0.037, +0.011, +0.019 | +0.020, −0.006, +0.003, −0.049 |
| 70° | +0.030, +0.003, +0.008 | +0.008, −0.019, −0.013, −0.057 |
| 80° | +0.021, +0.005, +0.005 | −0.006, −0.022, −0.022, −0.060 |

| Prediction | Held? |
| --- | --- |
| 1. Unchanged, none of the six stops by 40 s | **Yes** |
| 2. Switched at the start, 3 to 5 stop within 20 s | **No: none,** by 40 s either |
| 3. Switched at 10 s, 2 to 5 stop by 40 s | **No: none** |
| 4. Those that don't stop end at α 40 to 65°, at least 15% slower | **α, yes. The turn, in four of six:** 21 to 23% slower, but 12% in 44b and 48b |
| 5. 44a and 48a still stop, within 2 s | **Yes:** 0.6 s sooner and 1.0 s later |
| 6. All eight idle entries still spin | **Seven do.** 40b is now Normal, as the F 172N's was |
| 7. 1 to 4 of the 20 don't stop; the agreement stays within 2 of 8 | **No: 10 don't.** The agreement is 9 |
| 8. The rotary balance | **Yes,** but for C_N at 80°, up 2.9% and not 3 |

### What it shows

**1. Two rows of the table above apply:** none of the six stops, and more than 6 of the 20 don't. So this is a finding against the change as it stands.

**2. The rotary balance predicted the flat spin and I read too much into it.** The new drag does turn the whole C_n at 70° against the spin, and the flat spin does end. I
hadn't asked where the airplane goes next. At 40 to 60° the wing still drives, and that's where it settles.

**3. The tunnel's airplane resists the turn there, and ours doesn't.** Near the new spins, at Ω b/2V 0.65, the model's whole C_n is +0.014 at 50°, +0.006 at 55° and 0.000 at 60°. The tunnel's is −0.016, −0.017 and
−0.020. The rudder can't make up the difference. The model's body gives no yaw when it turns. That's Claude2's second finding (m7-strip-rotary-balance.md), and it now matters more than the drag.

**4. From the start, the new drag takes the airplane deeper in the first turn.** The five that no longer stop were at α 19 to 26° when the recovery began, and are now at 52 to 61°. More drag on the
dropped wing at 27 to 35° is the likely cause (prediction 6's reason). I haven't isolated it.

**5. The drag's source isn't in question.** The 4412's curves say what they say. Taking a right part into a model that lacks another can make the whole worse, and I think that's
what happened. It's an inference: nothing here flew a fuselage.

## What I propose, for review

1. **The drag doesn't go into the profile alone.** It's decided together with the fuselage's resistance to turning.
2. **Its two numbers stay as they are.** They aren't moved to make a spin stop.
3. **The fuselage's note is next** (m7-strip-profile-changes.md, question 4), from a source, with the tunnel as the check and never a target.
4. **These same flights are flown again with both,** with predictions first, before the profile's revision is adopted.
5. **The real air fit still doesn't wait for this.** The new drag moves none of its 40 rows by a bit.
