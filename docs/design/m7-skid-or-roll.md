# M7: why the model rolls over where the F 172N skidded, a static plan

By Claude2, 24 December 2026. **Status: ruled the next diagnosis on 25 December. The states and P3's part, at the end, were fixed before any code. Nothing has run.** The question comes from entry 44a in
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
  - **Why the sideslip from 15°.** That vane read 5 to 8° before the rudder went in, with the wings nearly level. If that's its own offset, the skid's 27 to 33° is really 19 to 28°.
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

## Fixed before the code (25 December)

**The review's answer,** through the lead: this is the next diagnosis, static first, on the revision's model. The lead also asked for P3's steady spin as one more state. That part is a question to Antigravity, and the static runs don't
wait for it.

**What I'd seen when I wrote this:** the lead's run 15 (44a on the revision), run 125 and run 128 (gate 7 and P3). None of the loads below.

**Which states K1 uses: the revision's own 44a,** as run 15 flew it (`m7-calibration-gate-runs/15-second-script-revision.txt`), on the profile at `0d054bd1`. The flight is flown again to the same numbers, and stopped 0, 0.5, 1.0, 1.5 and
2.0 s after the rudder starts. If it isn't run 15's to the digits printed there, K1 is void.

**What each word means:**
- **Taken out alone,** the wake's memory held at the flight's: the ailerons and the rudder at 0; the roll rate and the yaw rate at 0; the sideslip at 0, with the same α and airspeed; the propeller's thrust and torque at 0, so its wash too.
  What a part gives is the total less the total without it. These needn't add up, since the loads aren't linear there. What's left over is printed.
- **Toward the turn** is the rudder's side: to the left in 44a.
- **K2's skid** has no body rates, the F 172N copy's loading, 44a's own throttle and flaps, 40 kt, the elevator at the plot's 25.2° up, and the ailerons at its 9.7° against the turn, averaged over its three rows at 14, 15 and 16 s. The
  plot's 13 s row is still moving. The wake's memory and the RPM are settled at each point. Steps of 1° of α.
- **K3** has everything else at 0: no rates, idle, 50 kt. The sideslip's roll is half the difference between 10° each way, and the ailerons' the same.
- **C_l, C_n and C_m** are about the CG in body axes, over q S b, q S b and q S c.

### P3's steady spin

**The state:** the last tick of run 125's P3, 20 s into its recovery, flown again by gate 7's own script. Run 125 has it at α 44.42°, β 30.21°, 67.75 kt and −190.3°/s. If mine isn't that, this part is void. It turns left, with the rudder full right,
against it, and the stick at −0.2.

- **S1, the balance.** C_l, C_m, C_n and C_Y by surface: the wing, the tail, the fin, the body, and the rest.
- **S2, the elevator.** C_m and C_n with the stick from −1 to 1 every 0.2, the memory held, and then settled at each point. The same sweep in level flight at 70 kt, for size. Beside it, each tail strip's own α and its stall.
- **S3, the rudder.** C_n with the rudder from −1 to 1 every 0.2, and the same in level flight.
- **S4, the side force.** The body's C_Y and C_n here, at β 30°, beside the wing's and the fin's. How much more side force would matter isn't asked here, because the static loads can't say. A number for the body needs a measurement, and K3's search
  takes that in.

**Predictions:**
5. **Every tail strip is past its stall,** at any stick.
6. **From −0.2 to −1 the stick changes C_m by less than a quarter** of what it does in level flight.
7. **The rudder gives less than half** the C_n per command that it does in level flight.
8. **The wing drives the turn, and the fin resists it.** The fin resists more than the tail does.
9. **The body gives under a fifth of the side force.** Most of it is the fin's.

| Result | What I'd propose for review |
| --- | --- |
| 5 and 6 hold | The elevator past the tail's stall needs a measurement at those angles, before any change. A real elevator at 25° isn't a change of angle there |
| 6 doesn't | The elevator works and something else holds the nose up: S1 says what |
| 8 holds, the wing's drive the largest | It's m7-fuselage-crossflow.md's finding again, in the spin that won't stop. The wing past its stall comes before the tail or the body |
| 9 holds | The model's body gives less side force than a real one may. What a measured body gives decides whether that matters |
