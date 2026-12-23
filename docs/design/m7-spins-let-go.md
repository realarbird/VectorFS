# M7: the spins that don't stop, flown with the revised drag

The lead, 23 December 2026. **Status: predictions, before the code and the runs.** An exploration, test-only and reported only. It gates nothing.

m7-strip-profile-changes.md proposes a new drag past the wing's stall ("let go"), and says no spin was flown with it. This flies them, so that the review
has the answer beside the proposal. It uses Claude2's harness (m7-stall-spin-diagnosis.md, D6) and doesn't change it.

**Nothing here tunes the drag.** Its two numbers, −0.02 at 26°, came from the NACA 4412's measured curves. They don't move, whatever these flights do.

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
