# M7: three changes to the strips' data, and which of them the air fit must wait for

The lead, 23 December 2026. **Status: a plan for review, its first measurement run; revised after the review request.** Nothing in the
profile, the model or a gate changes here. **The result: the air fit has to wait for the twist, and for the stabilizer added since.**

**Revised since `018d4075`:** the NACA 4412's curves are read (section 1), and they replace that version's proposal for the drag. Question 2 changes
with it. A second measurement covers the new proposal, and **none of the fit's 40 rows moves.**

**Changed again on 23 December, after the spins were flown** (m7-wing-in-the-turn.md):
- **The fuselage's change is withdrawn.** NASA's own fuselage gives no yaw when it turns, as ours doesn't.
- **A new one takes its place:** the wing's pull along its chord deep in the stall, which two measured sections have and ours doesn't.
- **The twist matters most, and now has a source** (m7-wing-twist.md): Cessna's manual gives 3°, all of it outboard of the strut. That shape alone frees all 20 of the test spins.
- **The stabilizer joins them,** −3°30' from the same page. With all four, every one of the 20 stops.
- Sections 2 and 4, the order and questions 3 to 6 say so below.

Claude2's comparison with NASA's rotary balance (m7-strip-rotary-balance.md, on its branch) proposes three changes, "decided
before the air file is frozen":
1. the wing's drag past the stall from a measurement, in place of our estimate;
2. a yaw resistance for the turning fuselage;
3. the wing's twist.

This note says how each would be done, from which source, and in what order. It also asks a question that the proposal didn't:
**does the air fit read any of them?** The fit's 40 rows are stalls, climbs, level speeds, RPMs, fuel flows and a glide, all in steady,
straight flight. A change that moves no row can be made after the fit without fitting again.

## The measurement

An ignored test, `the_rows_beside_the_proposed_changes` in `strips/fit/runs.rs`. It predicts the 40 rows at the estimates, then again
with each change below, and prints each row's move in units of that row's own u. **It compares the model with itself.** It prints no
observation and no residual, so it says nothing about how well the model fits.

| Version | What changes |
| --- | --- |
| Drag, low | The wing's drag at 20.5° is 0.30, NACA TN 3361's 0012 at 20°, not our 0.12 |
| Drag, high | The wing's drag at 20.5° is the one that makes its chordwise force +0.05, the 0012's, at our own lift: 0.48 |
| Twist | The wing's incidence runs linearly from +2° at the root to −1° at the tip |

- **In both drag versions** the lift and the moment stand. From the lift's peak to 20.5° the chordwise force runs linearly. From there to
  90° the drag is Viterna-Corrigan's as now, only started from the new value.
- **The yaw resistance isn't run,** because the model has no place for it yet. It acts on yaw and sideslip rates, and none of the 40 rows
  turns or yaws.

**The rule, frozen now:** a change is one the fit doesn't read if every row moves by less than 0.05 u. The fit doesn't have to wait
for such a change. Any other change is decided before the real fit runs.

### Predictions, before the run

1. **Drag, both versions:** every row but the three stalls is identical to the bit, since no strip is past its peak in them. The stalls
   move by less than 0.05 u, which is 0.15 KCAS.
2. **Twist:** the stalls come 0.5 to 1.5 KCAS faster, 0.2 to 0.5 u. The level speeds move by up to 0.5 KTAS, 0.5 u. The climbs
   move by less than 0.15 u.
3. **So the fit has to wait for the twist alone** (and for the stabilizer, measured later: m7-wing-twist.md).

### The result

Run once at `4650e07d`; its output was committed unread (`docs/design/m7-calibration-runs/19-rows-beside-profile-changes.txt`).

| Version | Rows identical to the bit | The largest move | The fit reads it? |
| --- | --- | --- | --- |
| Drag, low | 37 of 40 | 0.006 u, the stall at flaps 30 | No |
| Drag, high | 37 of 40 | 0.013 u, the same | No |
| Twist | 1 of 40, the static RPM | **0.28 u**, the same | **Yes** |

| Prediction | Held? |
| --- | --- |
| 1. The drag moves only the stalls, by less than 0.05 u | **Yes.** They come up to 0.04 KCAS slower |
| 2. The twist: stalls 0.5 to 1.5 KCAS faster | **Yes:** 0.70 to 0.83 |
| Level speeds by up to 0.5 KTAS | **Yes:** at most 0.22, slower |
| Climbs by less than 0.15 u | **Not at altitude:** 0.17 u at 10,000 ft and 0.19 at 12,000 |
| 3. The fit has to wait for the twist alone | **Yes,** by the rule |

I made no prediction for the glide. The twist improves it by 0.06 u.

**What this doesn't show.** It's measured at the estimates, and the fit moves away from them. The drag's margin is about four times under the
rule, so I don't expect that to matter, but the real run's report should repeat the measurement at its answer. The spins and slice 2's
gates do read the drag, so they still have to wait for it.

### The second measurement: the revised drag

The same test, with a fourth version: **"let go"**, section 1's proposal. The three first versions run again beside it, and must repeat their output.

**Predictions, before the run:**
1. Every row is identical to the bit. Nothing changes up to 20.5°, and I expect no strip to be past it at any row's answer.
2. If one row moves, it's the stall at flaps 30, by less than 0.02 u.
3. So the fit doesn't read the revised drag either.

**The result:** run once at `0e8cf379`; its output was committed unread (`docs/design/m7-calibration-runs/20-rows-beside-the-revised-drag.txt`). **All 40
rows are identical to the bit,** so all three predictions held. The first three versions repeat their first output exactly.

It's measured at the estimates, as the first was, so the real run's report should repeat this version at its answer.

## Each change

### 1. The drag past the stall

**What `018d4075` proposed, and why it was wrong.** It kept Viterna-Corrigan from 20.5° and raised the drag there, from our 0.12 to
between 0.30 and 0.48. The 4412's own drag at 20.5° is about **0.18**, so nobody measured what that asked for. It would have
repaired the formula and not the section.

**The source:** SERI/STR-217-2559 (Ostowari and Naik, 1985), figures A.9, A.11 and A.12. It measured the NACA 4412 from −10 to 110°, as a
section and at effective aspect ratios of 12, 9 and 6 (half models on the tunnel's floor, which the report has already counted). The 4412 has the
2412's thickness and thickness distribution, and twice its camber.

**How it was read.** The figures were rendered at 300 dpi and fitted to their own grid lines, which leaves 0.0025 in cl and cd and 0.25° in α. Pass A
found each symbol's center by its outline. Pass B read them by eye. The two agree to 0.007 in cl, 0.004 in cd and 0.007 in the chordwise force. The
points to 47° are at R 0.5 × 10⁶, or 0.75 × 10⁶ at 23.3 and 25.0°; past that only R 0.25 × 10⁶ was run. The report finds little effect of Reynolds
number past the stall.

**The chordwise force, positive aft:**

| α | The 4412's section | The 4412 at aspect ratio 9, 6 | The 0012's section (TN 3361) | Ours |
| --- | --- | --- | --- | --- |
| 20.5° | −0.28 | | +0.05 (at 20°) | **−0.28** |
| 23.3° | −0.24 | | | −0.27 |
| 25 to 26° | **−0.02** | −0.01, −0.02 | +0.04 | **−0.26** |
| 30 to 32° | −0.02 | −0.01, −0.01 | +0.05 | −0.23 |
| 45° | −0.06 | −0.03, −0.02 | +0.01 | −0.16 |
| 60° | −0.08 | −0.05, −0.04 | −0.02 | −0.08 |
| 70 to 75° | −0.09 | −0.04, −0.05 | −0.07 | −0.03 |

- **Our estimate at 20.5° is right.** Its chordwise force is the 4412's.
- **What ours misses comes next:** between 23 and 25° the flow lets go, and the forward pull goes with it, all at once. Viterna-Corrigan started at
  20.5° carries the pull on to 60°.
- **After that the two sections agree** with each other to 0.08, and with zero to 0.09, up to 80°.

**The proposal.** The lift and the moment stand.
1. To 20.5°, the drag stands too.
2. From 20.5 to 26° the chordwise force runs linearly from ours, −0.28, to **−0.02**.
3. From 26 to 90° the drag is Viterna-Corrigan's, started at 26° from there. To 80° it stays within 0.09 of the 4412's section, and within 0.06 of it at
   aspect ratios 9 and 6.
- **The ranges:** the pull is gone somewhere from 23 to 26°, and is between −0.07 and +0.05 when it is. The 2412's own angle isn't measured. The 0012 has let go by
  20°, and the 4412 by 25.
- **Why the lift stands.** The 4412's lift falls from 1.18 to 0.90 in the same two degrees. The lifting line reads the lift, so copying that would give its
  solve a steep new slope, at an angle that has no source for the 2412. The drag isn't read by the solve.
- **What that costs:** the normal force is 27% over the 4412's section at 26° and 15% at 32°, against 15% and 3% now. From 40° up it's within 4%, where now it's
  10 to 12% low.
- **It also raises our own normal force** by 5 to 11% from 40 to 70°. In the rotary balance's fastest turn ours already matches, so this may put it over. That
  isn't run.
- **The alternative is to hold the normal force,** as Claude2's second run did. It keeps that match, and changes the lift the solve reads by up to 0.12. I'd keep the
  lift: a section's table should follow section data, and the solve stays untouched.
- **The tail and the fin stay as they are.** Their 0009 is made the same way, and nothing here measured it.

**The plate's drag (the profile's item 4) stays too, though the wing's length does matter.**
- From α 40 to 90° the 4412 at aspect ratio 7.48, between the report's 6 and 9, carries **0.70 to 0.76** of the section's normal force. The profile
  takes the section's and says that the lifting line supplies the rest. Past the stall it doesn't.
- That accounts for the rotary balance's airplane when it isn't turning, where ours is 32 to 35% high (α 70 to 90°).
- When it turns, ours is within 6% (α 40 to 80°, Ω b/2V 0.85). Lowering the plate's drag would spoil the spin to repair a deep stall that doesn't turn, so I'd
  record it and change nothing.

### 2. The turning fuselage: withdrawn

**Tested and dropped, 23 December.** The method below was run on NASA CR-3246's own fuselage before its measurements were opened, and failed (m7-fuselage-crossflow.md). That fuselage alone gives almost no yaw at any
angle or rate. The plan is kept as it was written:

- **A source on the forces:** NASA TR R-29 (Polhamus, 1959), "Effect of Flow Incidence and Reynolds Number on Low-Speed Aerodynamic
  Characteristics of Several Noncircular Cylinders With Applications to Directional Stability and Spinning". It measured fuselage-like
  cross sections broadside to the flow, and applies them to a spinning body by the crossflow method.
- **The shape:** the loft's own fuselage depth and width along its length, cut into stations. Each station's force comes from the air's
  velocity across it, the turn included, so the resistance to yaw follows and isn't a separate number.
- **It's new physics in the body element,** so it needs its own note, with gates before code: zero at no crossflow, symmetric left and right, no
  energy added, and no double counting with the body drag (A3), which the fit moves.
- **The last point can reach the fit.** If the crossflow force also acts in pitch, it would add drag at an angle of attack, and the
  rows would see it. The note has to say which, and rerun this measurement.
- **The rotary balance stays the check.** Nothing is fitted to it.

### 3. The twist

- **It has a source** (m7-wing-twist.md). Cessna's service manual for the 1969 to 1976 Model 172 gives 3° of washout, none of it inboard of the lift strut and all of it between there and the tip rib.
- **The proposal:** the inner panel at one incidence, the outer panel washing out by 3° to the tip. The break stays at 2.75 m, 0.20 m outboard of the strut station, because it has to fall on a strip's edge.
- **The root's incidence is second hand:** 1°30', quoted from Jane's 1977-78 by a performance study. Ours is 2.0°, the legacy model's. That's in question 3.
- **The stabilizer's incidence is in the same paragraph:** −3°30', where ours is −1.5°. That's question 6.
- It moves the trims and the stall, so every gate of slice 2 that evaluates the profile reruns.

### 4. The pull deep in the stall: new

- **The fault:** past about 45° our section has almost no force along its chord. The 4412's section pulls forward by 0.06 to 0.09 from 45 to 75°, and the 0012's by 0.02 to 0.08 from 60 to 90° (section 1's table, and TN 3361). I had called that close enough. In a spin the inner
  wing works at exactly those angles.
- **The proposal:** from 26 to 90° the force along the chord is the mean of the two, since the 2412's camber is halfway between theirs: −0.025 at 45°, −0.05 at 60°, −0.08 at 72.5° and −0.08 at 90° (the 0012's alone there). It joins the drag's −0.02 at 26°,
  and returns to the table's own by 110°. The force square to the chord stands, so past 26° this changes the lift as well as the drag.
- **The fit doesn't read it,** by section 1's result: no row has a strip past 20.5°. I haven't run that measurement again with it.

## The order

1. The measurement: done. The fit waits for the twist.
2. The twist's source, then a decision on it. **After that nothing here holds up the real
   air fit,** if question 1 is answered yes. Its other conditions stand (D1 to D7 ruled on, the handbook's pages, the selection's hash).
3. The drag's proposal (section 1), once reviewed. It can go on beside the fit. **It doesn't go in alone:** by itself it makes the spins worse
   (m7-spins-let-go.md).
4. The pull deep in the stall, with the drag and never without it. (This was the fuselage's note.)
5. One revision of the profile with everything approved, then slice 2's gates once (m7-calibration-gates-rerun.md), the rotary balance
   comparison, and the spins that don't stop.

**The spins are judged by flying them,** not by the rotary balance. Nothing here promises that they'll stop. With the drag alone they don't: none of the six stops, and
10 of the 20 entries don't, where 6 didn't.

## Questions for the review

1. **The rule:** may the real air fit run without waiting for a change that moves no row by 0.05 u?
2. **The drag** (revised): the 4412's let-go, −0.02 by 26°, then Viterna-Corrigan from there, with our lift standing? Or the 4412's lift as well, and the
   solve's gates rerun for it? And is it right to leave the plate's drag alone?
3. **The twist:** the manual's shape and 3°, as section 3 has it? And the root at 1.5°, from the second-hand Jane's figure, or our 2.0° until someone reads a source?
4. **The fuselage:** withdrawn, so there's nothing to decide. Do you agree that CR-3246's body alone settles it?
5. **The drag, the deep pull and the twist together?** I propose one revision with all three, and the stabilizer (question 6). Without the twist, 2 of the 20 test spins never leave the stall. Without the deep pull 4 don't, measured with the even twist (m7-wing-in-the-turn.md).
6. **The stabilizer:** −3°30', from the same manual, in the same revision? I propose yes. It moves four of the 40 rows by just over 0.05 u, so it can't wait for the fit. With it and the other three, all 20 test spins stop (m7-wing-twist.md). Alone it makes the flat spin worse, so it shouldn't go in without the drag.
