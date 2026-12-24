# M7: why the model rolls over where the F 172N skidded, a static plan

By Claude2, 24 December 2026. **Status: a plan, for review. Nothing is coded and nothing has run.** The question comes from entry 44a in
m7-stall-spin-diagnosis.md ("Part 2's results"). It starts only if Antigravity agrees that it's next, and it changes nothing in the model.

## What the two records already show

From `12-second-script-estimates.txt`, which prints the model beside the report's plot (page 130):

| | The F 172N | The model |
| --- | --- | --- |
| Heading, from the rudder's start to 2.5 s after | 18° | 18° |
| Sideslip, over the same time | **+19°** | +2° |
| Bank, over the same time | 11° | **66°** |
| Aileron against it, 1.5 s after the rudder starts | 5° | 13° |

- **The model yaws as the airplane did.** The whole difference is the roll. In the airplane the nose swung and the path didn't follow, so the heading became sideslip.
- **The airplane then held its skid for 3 s,** from 13.0 to 16.0 s on the plot: 40 to 45 kt, sideslip 27 to 33°, bank 12 to 16°, full rudder, and 9 to 10° of aileron against it.
  So its rolling and yawing moments nearly balanced. Even with each read 2° off, the bank's acceleration was under 5°/s² and the heading's under 4°/s². That's a net
  **C_l under 0.003 and C_n under 0.005,** at our inertias.

**A correction.** I wrote that the model's extra aileron "should hold the bank up, not down". **That's wrong for this model.** D2 found that its ailerons reverse at α 15 to 18°.
At half travel and α 19 to 22° they roll it the wrong way at C_l 0.011 to 0.015, and yaw it the wrong way as well. In 44a the model was at α 19 to 25° with two thirds
of its aileron in. So the ailerons may have helped to roll it over.

## The runs

Static only: the loads at fixed states, with no new flight. On the lead's profile revision.

**Which states K1 uses,** at the lead's suggestion: the ones 44a passes through **on the revision,** if Antigravity lets the second script fly on it. If it doesn't, they're run 12's, from today's
profile, and the revision's airplane wouldn't pass through those. **This note will say which before K1 runs.**

- **K1, what rolls the model.** At the states the model passed through in 44a, 0, 0.5, 1.0, 1.5 and 2.0 s after the rudder starts: C_l and C_n in total and by surface. Then each
  of these is taken out alone, with the wake's memory held: the ailerons, the rudder, the roll rate, the yaw rate, the sideslip and the propeller.
- **K2, whether the model could hold the airplane's skid.** At the plot's conditions, averaged over 13.0 to 16.0 s, with α swept from 10 to 36°, and the sideslip at 15, 20, 25, 30 and
  35°: C_l and C_n. The question is whether both ever come under the airplane's 0.003 and 0.005 together. The rudder is tried at 20°, where the plot's axis ends, and at 25°.
  - **Why from 10°.** The vane averages 32° over those 3 s. With the wings level it reads 8 to 16° too high, by the report's own pitch and climb angle (m7-stall-spin-diagnosis.md), so that puts the
    airplane at 16 to 24°. Nobody has measured the error in a skid. 10° allows for one of 22°, and it's below the model's stall, so the sweep covers a wing that hasn't stalled too.
  - **Why the sideslip from 15°.** That vane read 5 to 8° before the rudder went in, with the wings nearly level. If that's its own offset, the skid's 28 to 33° is really 20 to 28°.
- **K3, the parts of that balance.** The roll from sideslip alone, and from 10° of aileron alone, against α from 8 to 36°.
- **Beside K3, a search for measurements** of either past the stall, on a high-wing airplane of this shape. NASA CR-3097's model B is one place to look. Nothing is chosen for how it changes a spin.

## Predictions

1. **K1:** the ailerons hold the bank up at 0.5 s and push it over from 1.5 s, where they give at least a quarter of the C_l toward the turn.
2. **K1:** at 2.0 s the roll rate gives the most, by D1's lost damping. The sideslip gives under a tenth, since there's hardly any.
3. **K2:** the model can't hold the skid at any α from 14° up. C_l is out by 0.02 or more, toward the turn.
4. **K3:** the sideslip's roll doesn't change sign from 8 to 36°, and the ailerons' does.

## What the answers would mean

| Result | What I'd propose for review |
| --- | --- |
| K1 as predicted | The ailerons' effect past the stall needs a source. One flight of 44a with the pilot's own ailerons would show how much it matters, after its own review |
| The roll rate gives most from the start | It's D1's lost damping again, and the ailerons are second. The wing's spread of stall is what matters, which the revision's twist changes |
| K2: the model can balance at some α | The skid exists in the model, and the entry's timing misses it. That points at the script, not the airplane |
| K2: it can't, and one part is far outside K3's measurements | That part is the finding, with its source |

**What it can't say:** one flight is one flight. The report's sideslip comes from a vane that may read off, and its airplane isn't ours.

## Questions for the review

1. Is this next, ahead of the other open findings?
2. On the revision only, or on today's profile too?
3. Are 0.003 and 0.005 a fair reading of a skid that held for 3 s?
