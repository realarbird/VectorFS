# M7: the strips' second profile revision, as proposed

By Claude2, 25 December 2026. **Status: the sources, numbers, gates and predictions are fixed here, before any code. The lead has read it, and its corrections are in ("The lead's reading", at the end). Antigravity
has approved it whole (`9e7a890e`). It's coded, and its tables are in the profile. Of R1 to R8 all pass but R7, whose jump is an older fault and not this revision's ("R2 and R4 to R8, as run", at the end). One rule changed, which Antigravity has still to ratify ("As coded"). Its blind test, prediction 2, fails by 0.9°, so by its own rule it goes back to review and nothing more is run on it.** Its reasons are in
m7-sideslip-at-full-scale.md, m7-controls-at-the-stall.md and m7-skid-or-roll.md.

**Two things to know before the numbers (26 December).** They go to Antigravity together with repair A (m7-jump-at-180.md) and the section past 90°, as one request:
- **Whether a left spin stops hangs on a number with no source.** The fin's effect comes back in full at α 25°, and the 25 is mine. With 22, 25 or 35° in its place, 2, 8 or 10 of the first script's 10 left entries go on. Without the fade none does.
- **The fin's fade is why fewer entries come out by themselves:** 8 of 20 with it and 15 without. **That doesn't show that the fade is wrong.** The lead asked whether our wing drops too easily and a strong fin was only hiding it. By the rule fixed beforehand that's wrong at idle: the airplane skids first, and its wing drops after (m7-what-rolls-it.md). The profile stays as it is, by the lead's word. The fade is also why the heading hold rocks the wings at 55 kt with full tanks (m7-strip-heading-hold.md, run 234).

**In short:** four changes, each from a measurement and none fitted to a flight.

1. The body pushes back in a sideslip.
2. The body turns the nose away from the wind, up to the stall.
3. The fin loses effect as α rises toward the stall. The rudder doesn't.
4. The ailerons, elevator and rudder change the maximum lift, as real ones do.

**They come before the real air fit,** so the gates are rerun once. That order is the lead's, and Antigravity is asked to confirm it.

## The source, and how it's carried over

Changes 1 to 3 are from the full-size airplane of [NASA TN D-7149](https://ntrs.nasa.gov/citations/19730016341), α 0 to 18° and up to 8° of sideslip. **What our model lacks is the measured value less our own,** with
the fin off (run 143). It's scaled to our body, by its side for the push and its volume for the turn:

| | The mockup | Ours | Ours over theirs, as a coefficient |
| --- | --- | --- | --- |
| Side area, no fin | 7.3 m², measured off its drawing | 6.55 m², from the loft | 0.90 |
| Depth × width × length, summed | 7.3 m³ | 6.2 m³ | 0.86 |

The mockup's figures are by eye, good to about 5%. **It had its wheels up and no struts.** The 172's gear and struts add to the push, and I have no source for how much, so nothing is added.

## The changes

u, v and w are the airplane's velocity through the air along its body axes, and V its size. **Every table is read at one angle, asin(w/V),** worked out as atan2(w, √(u² + v²)). It's α when there's no sideslip, and 0.04 to 0.18° less at 8° of
sideslip. With α itself the forces would jump: in a wind from abeam or behind, w crossing zero throws atan2(w, u) from one end of a table to the other. By hand, a parked airplane's push in a 25 kt crosswind would go from 442 to 639 N. Each table is linear between its points and held at its ends. The new terms are for the
airplane's sideslip only and not for its turning: NASA CR-3246's body gave almost no yaw at any rate (m7-fuselage-crossflow.md).

**1. The body's side force:** −½ρ S |V| v × c. It acts at 13.7% of the mean chord and at the datum's height, where the tunnel took its moments.

| α | 0° and under | 8° | 16° and up |
| --- | --- | --- | --- |
| c, per radian | 0.27 | 0.30 | 0.39 |

**A check from another source:** broadside on, 0.39 is a drag coefficient of 0.96 on our body's side. NASA TR R-29's sections give 0.7 to 1.4.

**2. The body's yaw:** ½ρ S b u v × n, about the body's z axis.

| α | 4° and under | 8° | 12° | 16° and up |
| --- | --- | --- | --- | --- |
| n, per radian | −0.030 | −0.022 | −0.013 | 0 |

**3. The fin's sideslip factor** is 0.8607 now, at every α. It's multiplied by:

| α | 0° and under | 4° | 8° | 12° | 16° | 18° | 25° and up |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Multiplier | 1 | 0.90 | 0.75 | 0.57 | 0.38 | 0.36 | **1** |

- To 18° it's how much faster the measured fin fades than ours. It's the mean of the yaw's fade and the side force's, which agree to 0.13.
- The rudder's effect, the yaw rate's and the propeller's don't pass through this factor today, and still won't. The tunnel measured the rudder's as steady to 16°.

**4. The controls' maximum lift.** The change of the section's limit for a control that pushes the way the lift points, and for one against it:

| Change of c_l,max | 5° | 10° | 15° | 20° | 25° |
| --- | --- | --- | --- | --- | --- |
| Ailerons and rudder, with the lift | 0.14 | 0.25 | 0.32 | 0.47 | 0.52 |
| Ailerons and rudder, against it | −0.16 | −0.35 | −0.51 | −0.67 | −0.76 |
| Elevator, with the lift | 0.08 | 0.21 | 0.25 | 0.36 | 0.45 |
| Elevator, against it | −0.18 | −0.37 | −0.55 | −0.76 | **−0.82** |

- **Sources:** ARR L4I11f and ARR L5C01, as m7-controls-at-the-stall.md has them, rounded to 0.01. The lead read both charts again: every point is within 0.005 (m7-control-limits-second-read.json; it isn't blind, and says so).
- **The 25° column is for the F 172N copy's rudder.** Our own rudder stops at 16.2° and the ailerons at 20°.
- **One number sets a measured point aside: −0.82, Estimated, for −1.07.** The section's lowest lift at 25° was measured, −0.001 at −16.1°. It's out of line with its neighbors at 20° and 30° by 0.31, so I take their middle. The tail's own 25° point
  goes the same way by about 0.10, so part of it may be real. **Gate 7's P3 and the second script fly once with −1.07 too,** reported only.
- **It works for negative lift too,** with the two rows' places exchanged. Between, over the 5° below the angle of no lift, one side's change gives way to the other's.
- **Past the strip's own stall it fades to nothing in 10°,** by the same curve as the flaps'. The flaps' own stay as they are, to 90°.
- **The 10° is Estimated,** from one section: Gregorek's 0.38c aileron, 10° up. Worked by hand on our tail's section, 10° up would take 0.24 at 6° past the stall and 0.10 at 9° past. Measured, it's 0.15 and 0.14.

## What the fin's fade past 18° rests on

**Nothing at full scale.** The full-size readings stop at 18°. Past it there's one small model, NASA CR-3201's, at a Reynolds number of 119,000. Its turning effect is weakest at 18 to 20° and back by 25 to 30°. The choices:

| | Past 18° | For | Against |
| --- | --- | --- | --- |
| **A, proposed** | Back to 1 by 25° | It has the only measured shape. From 25° up the fin is exactly as now | One small model, and the 25° is mine |
| B | Held at 0.36 | It needs no other source | CR-3201 shows the opposite, and the fin would be a third as strong in every spin |
| C | No fade at all | Nothing changes in the spins | It drops a full-scale measurement at the angles where the airplane stalls |

**The body's push past 18° is held at 0.39** on the broadside check above, and its yaw stays at 0 on CR-3246's.

## What it leaves out

- **The roll from sideslip past 12°.** Ours falls to a quarter of the measured by 16°, and CR-3201's stays high through the stall too. But the gap opens as our outer wing stalls, and the mockup's wing has another section. So I can't tell what's the
  body's and what's the wing's, and I don't propose a number.
- **The elevator with the stick forward in a spin.** There's still no source.
- **Our fin past 30°.** It stalls there because each strip feels only the air across its span line (m7-fin-at-high-alpha.md). The rudder's measurements favor that and the sideslip's don't, so nothing is proposed.

**So this isn't a cure for G6.** In P3's steady spin, at α 44°, only the body's push changes much.

## In the code

- `BodyElementDefinition` gains the two tables and the point. `WingBodyInterferenceDefinition` gains the fin's table. `ControlSpanDefinition` gains a table of (deflection, with, against), empty for the flaps and the trim.
- **All four can be left out.** Without them the evaluator does what it does today, to the bit, and a field that's left out isn't written, so today's files and digests keep their bytes.
- C9 stays as it is. New checks refuse a table that isn't increasing, a control's that doesn't start at zero or doesn't reach its travel, and numbers out of bounds.
- **No new format version** (the lead). The strips have flown only in tests, and an older build refuses a file with a field that it doesn't know. Once players fly the strips, any later field needs a version.

## Gates

| | Gate | Passes if |
| --- | --- | --- |
| R1 | Left out is today's | With the four left out: gate W's digests and the legacy corpus are unchanged |
| R2 | Mirror | A state and its mirror image give mirrored forces to the bit, at α −20 to 90° and sideslip to 30° |
| R3 | The numbers | Gate 4 holds every table's points and provenance. Each check is caught by a mutation |
| R4 | The solver | Gate E item 5, B1 and B2 pass with the controls at both stops |
| R5 | Beside the full-size airplane | Run 143's comparison again: C_n within 4 and C_Y within 12 of the measured at every α from 0 to 18° |
| R6 | The ailerons | At 16° they give 0.025 to 0.037, where 0.031 is measured |
| R7 | No jumps | Parked, wind of 15 and 25 kt from every degree around, w from −0.5 to +0.5 m/s in steps of 0.01: no step moves the push, the yaw or the fin's force by over 1% of its largest. **With atan2(w, u) it must fail** |
| R8 | The file | Without the new fields every strip file and digest keeps its bytes. The build before the change refuses a file with any one of them, by name |

**R5 and R6 aren't blind:** the numbers come from the same report. They show only that the code does what this note says. **The blind test is flight 90,** below, which was flown by an F 172N and isn't used for any number.

**Rerun, once each,** beside the standing suite: gates E item 5, B1, B2, B4, the fade's, 6 and 7 revision 1; step 6's T1 to T8; the heading hold's HH2 to HH6; the 40 air rows and 11 ground rolls; both spin scripts. The fitting tool's gates run after the review.

**A gate that fails is a finding.** No number here moves for it.

## Predictions

1. **All pass but R6.** By hand, R5's C_n is +16, +14, +12, +10, +8 and +7 from α 0 to 18°, and its C_Y −104 to −87. Its tightest point is α 4°, 3.6 of the 4 allowed.
   **R6 should fail, by about 0.001.** I set its band without checking it against run 148, which gave 0.0377 at 16°. I'd have said that the 10° fade brings it down, and it can't: in that run no strip with an aileron was past its stall at 16°, so no fade
   acts there. The band stays. The ailerons are about 1.2 times too strong at 16°, as they already are at 6 to 12°, and a failure is recorded as that.
2. **Flight 90, blind:** at α 9° and 17.5° of rudder the yaw balances at 16 to 22° of sideslip. The F 172N held 17 to 23°.
3. **K2's skid:** 25° of rudder at α 16° balances the yaw at 25 to 40° of sideslip, where it's 15° now.
4. **The 40 rows** move by under 0.02 u, and the 11 rolls by under 0.5%. All are flown straight.
5. **The nose's swing slows** by 15 to 25% at 65 to 90 kt. I expect the heading hold's half gain to pass HH2 to HH5, and HH6 to fail somewhere at 55 to 60 kt.
6. **Gate 7:** G1 to G5 pass. **G6 still fails on P3,** whose steady spin moves by under 3° of α and 15% of its turn.
7. **44a:** 2.5 s after the rudder starts the sideslip is over 12°, where it's 5° now and 27° was flown. The bank is under 45°, where it's 55° now and 12° was flown.
8. **The first script:** 11 to 15 of 20 end as the F 172N's did, where it's 13 now.
9. **The second script:** 5 to 8 of the 8 idle entries still lose over 300 ft, where it's 8 now.

| Result | What follows |
| --- | --- |
| 2 fails | The fin's fade is wrong for our airplane at the angles it was measured at. It goes back to review before anything else is run |
| 5 fails | The heading hold's gain is looked at again before step 7's last part. The profile doesn't move |
| 6 fails because P3 stops | It's reported with each change left out in turn, so the cause is known, and not claimed as a cure |
| 8 falls under 11 | The change that causes it is found the same way. The sources still decide |

**Reported beside them, and not a choice:** gate 7's P1 to P4 and 44a, once each with the fin's return ending at 22° and at 35° instead of 25°. That shows how much rests on my 25°.

## Questions for the review

1. **Does this go in before the real air fit?** The lead says yes. If prediction 4 holds, the fit's rows hardly see it, so nothing is lost but the gates' time.
2. **Choice A for the fin past 18°?** The lead's choice too.
3. **Four things as Estimated:** the ailerons' maximum lift from a symmetrical 9% tail; the 10° fade past the stall, from one section at one deflection; the elevator's −0.82; and the body's size against the mockup's, by eye.
4. **The roll from sideslip:** left out until its cause is known. Agreed?

## The lead's reading

25 December, before any code. It changed five things here:

1. **The tables' angle** was atan2(w, u), which jumps in a wind from abeam or behind. It's asin(w/V) now, and gate R7 is new.
2. **The reason for −0.82** was wrong. I'd said that the curve ends before its lowest point, and it doesn't. The two flights with −1.07 are new.
3. **R6** is now predicted to fail, with its band as it was.
4. **The rudder's row** has its 25° column.
5. **R8** is new, for the format's two conditions.

## As coded: the mirror gate fails, and one rule has to change

25 December. The four tables, the evaluator, the checks and gates R1 to R8 are written (`67428a14`, `c799e8ab`). R1 passes. **The profile doesn't have the tables yet,** so nothing the game or the standing gates fly has changed. The gates put the tables on themselves.

**R2 fails** (run 164, `m7-strip-runs/164-revision-2-mirror.txt`). I saw the cause first, from two standing tests that failed once the tables were in the profile: gate 3 and gate W's item 4. Their bound is 1e-11 and they were off by up to 9e-4.

| 1,242 states | Not mirrored past rounding (1e-8 N or N m) | Gate 3's failures |
| --- | --- | --- |
| Without the tables | 18, all at no sideslip and no rotation, α 65 to 90° | 0 |
| With them, as approved | 186 | 36 |
| With them, the 5° centered (a trial, not kept) | 6, all at no sideslip | 0 |

**1. The rule itself isn't symmetrical.** Change 4 says that "over the 5° below the angle of no lift, one side's change gives way to the other's". On the wing and the tail that's harmless, because a mirrored state swaps the two halves and each keeps its own section. The fin is one surface, so its section is what gets mirrored: −2.5° is halfway
between the two changes, and +2.5° is all of one. The code does what the note says. The mistake is mine, in the note.

**Proposed: the same 5°, centered on the angle of no lift,** 2.5° each way. One function changes and no number does. It's where the lift is a straight line, so on the wing and the tail it should hardly show.

**2. "To the bit" can't be met by anything.** Without the tables every one of the 1,242 states already differs from its mirror by rounding, up to 4e-11 N or N m. **Proposed wording for R2:** no state that's within 1e-8 without the tables goes past it with them, and the body's own new terms mirror to the bit. The new terms already do, in all 1,242.

**3. The other 18 states are an older fault, in the fin.** Somewhere from α 60 to 65° up, with no sideslip, the air reaches the fin from behind, less the wing's wake. There the solver takes the fin's angle as +180° or −180°, by which side of zero the crossflow falls on, and gives it its full lift one way or the other. The side force at a sideslip speed of a billionth of a meter per second, at 78 kt:

| α | 60° | 65° | 70° | 80° | 89° | 90° |
| --- | --- | --- | --- | --- | --- | --- |
| Fin's side force, N | 0 | 0.6 | 6.6 | 115 | 6,600 | 8,100 |

- It should be nothing at all of them. At 90° the air runs along the fin's span. 8,100 N is 4.6 times the wind's pressure on the whole fin (1.80 m²), where a plate held broadside gets about 2 at most.
- **It isn't what holds P3.** On that spin's last state the air meets the fin from ahead and the side, at 41 to 46°, and the force changes smoothly with sideslip.
- It isn't part of this revision and nothing here changes it. It needs its own item: where the flat spins reach α 80° it may matter.

**When these were put to the lead,** R4 to R8 hadn't been run, so their results can't have shaped either proposal. The profile's numbers and their provenance are ready as `m7-strip-runs/164-revision-2-profile.patch`.

### The lead's rulings, 25 December, about 15:03 UTC

1. **The 5° centered on the angle of no lift: go ahead, and Antigravity has to ratify it before this lands.** It's a change to text that Antigravity approved. It goes in the next request as a named change, with the order it happened in: R2 and the two standing gates failed first, and R4 to R8 hadn't been run.
2. **R2's wording: agreed, on the same terms.** The gate also prints the largest difference with and without the tables, so that the 1e-8 can be judged beside the real rounding.
3. **The older fault in the fin** goes on the open list as its own item. This revision doesn't change it.
4. **Before the long gates, P1 to P8 fly on the manufacturer's inertia** (m7-spins-on-the-manufacturers-inertia.md). If that's what holds P3, both go to Antigravity together.

### Centered, it mirrors, and then a standing gate fails

25 December, 16:00 UTC. With the 5° centered (`21b191d1`) and the tables in the profile, the pins move as they should, and **one standing gate fails that has nothing to do with a pin: gate 4, how much the answer depends on the number of strips.** At α 0° with 10° of elevator the pitching moment moves by 2.84% from 16 strips to 32, and 2.5% is allowed.
**So the tables are out of the profile again,** and R4 to R8 still haven't been run.

**The cause is wider than the 5°, and it's in change 4 as approved too.** A change of the limit is applied the way the flaps' is: the section's lift line slides along by change over slope. That leaves a straight line where it was. **The tail's and fin's measured line isn't straight.** Its slope is 0.08 a degree near zero lift and 0.16 by 1.5°. So its waves slide too.

- **In ordinary flight, far from any stall, change 4 moves the tail's lift by up to 0.04.** At α 0° with 10° of elevator, the airplane's pitching moment goes from −0.077 to −0.101. I said above that "it should hardly show". That's wrong.
- Centered, the change itself also varies fastest at 0°, where the tail is in that case, and that's what fails the gate.

**A trial of five forms** (run 171, `171-limit-change-forms.txt`, its code kept as a patch and not in the tree). All have the same table of numbers. Only how the two sides' changes come in differs:

| | Not mirrored past rounding, sideslip 4 to 30° | Gate 3's failures | Gate 4's worst, pitch | Moves the tail's lift, −5 to 8°, 10° of elevator: mean, most |
| --- | --- | --- | --- | --- |
| 1. As approved, over the 5° below no lift | 149 of 1,035 | 36 | 1.61% | 0.022, 0.042 |
| 2. The 5° centered (ruling 1) | 0 | 0 | **2.84%, fails** | 0.022, 0.046 |
| 3. Each side over 5° from no lift, on its own side | 0 | 0 | 1.61% | 0.016, 0.048 |
| 4. Each side from no lift to the plain section's stall | 0 | 0 | 1.61% | 0.006, 0.030 |
| **5. Each side from no lift to its own stall, as the control moves it** | **0** | **0** | **1.61%** | **0.007, 0.038** |

**Proposed: form 5, in place of the 5° altogether.** Each side's change grows from nothing at the angle of no lift to all of it at that side's own stall, on the same smooth curve.

- **It's what the measurements are:** a change of the highest and lowest lift, and not of the lift in between.
- **It has one number less.** The 5° goes, and the stall's angle is already the section's own.
- **From the stall on it's the approved rule exactly.** Form 4 isn't: where a control lowers the limit, the stall comes sooner, and form 4 has only part of the change by then. That's why it's not form 4, which moves the lift slightly less.
- **I chose it after seeing this table,** and not blind. No flight, and none of R4 to R8, was run on any of the five.

**Something the trial also shows, in all five:** the 10° fade is as approved, and where a control lowers the limit it lets the lift come back. With 25° of elevator the table asks for no more than −0.43 of lift, and the section does stall there, at about −4°. By −14° the change has faded and the lift is the plain section's again, about −1.0.
I don't know what a real one does there. Both of the fade's measured points are for the control up and within 9° of the stall.

**The lead's ruling, 25 December, 16:03 UTC:** yes to form 5 in place of ruling 1. **It isn't approved yet.** It goes to Antigravity for ratification, with the order things happened in, and with my having chosen it after seeing run 171's table. The lift that comes back past the stall stays as approved, and is listed as open.

**One more check first, fixed by the lead before it was run.** For the tail, the fin and an aileron section, at every whole degree of deflection to the stops, from 30° below to 30° above no lift in steps of 0.25°:
- **a.** between the two stalls the lift never falls as the angle grows, except where the plain section's own lift does;
- **b.** at each side's stall the change is the table's, to rounding.

If either fails, I stop and tell the lead. If both pass, the tables go into the profile and R4 to R8 follow.

**As coded** (`revision_2_the_change_between_the_stalls`), with what I had to pin down:
- The strip with the most of the control on it. The two stalls and the stops themselves are added to the angles and deflections.
- "Where the plain section's own does" is read strictly: where the table falls between the two angles it's read at, and those two are in order.
- The same numbers for the rule as approved are printed beside it, for the report alone.

**My prediction, before the run: b passes, and a fails** for the elevator from somewhere between 15 and 20° up, on the side it works against. At 25° that stall is only about 4° from no lift, so the whole change of 0.82 comes in over 4°, and it doesn't have the shape of the section's own curve there. I'd expect the approved rule to do no better.

**As run** (run 173 at `94a282d1`, committed unread): **b passes everywhere, and a fails. So the work stops here for the lead,** the tables stay out of the profile, and R4 to R8 haven't been run.

- **Where it fails:** one aileron down by 13 to 20°, in negative lift, from its stall at −7 to −9.5° up to about −6°. One to three steps of about 114 fall.
- **By how much:** 0.028 of lift at most, at 20°. At 15° it's 0.006.
- **The elevator and the rudder pass at every deflection,** and so does an aileron going up, or down by 12° or less.
- **The approved rule does better here.** It has one falling step in the whole table, by under 0.0005, at 20° of aileron down.
- **My prediction was wrong twice:** it isn't the elevator, and the approved rule does do better.
- **Why:** the 2412's lift bends early on its negative side, from about −10°. The change comes in fastest halfway to the stall, and there the table is already read from that bend. The tail's and fin's section is nearly straight up to a sharp stall, so it isn't touched.

**What could be done, for the lead to choose. None of it has been tried:**

| | For | Against |
| --- | --- | --- |
| Keep form 5, and list this | Small, and only in negative lift with an aileron well down. Gates 3 and 4 and the mirror pass | It breaks a condition set before the run |
| Each side over 5° from no lift, or up to its own stall where that's nearer | Closer to the approved rule, which has almost none of this. b holds by its making | The 5° is back. It moves ordinary lift about twice as much as form 5 does. Not known to pass a |
| Another way of bringing it in, that can't fall by its making | Ends the question | New text and a new reading of the source |

**I'd try the second,** on the mirror, gates 3 and 4 and this check together, before anyone chooses.

**The lead's ruling on that, 25 December, 20:37 UTC:** the second, as the last trial. Fixed before it's run:
- **It's judged on all of these together:** the mirror (R2), gates 3 and 4, and the check's a and b. The lift it moves in ordinary flight is reported beside the five forms, for information.
- **If it passes them all,** it replaces form 5, the tables go into the profile, and R4 to R8 follow.
- **If it fails any,** no sixth form is tried. Form 5 goes to Antigravity with check a recorded as failed (one aileron down, in negative lift, 0.028 at most), and R4 to R8 run on form 5.

**My prediction, before the run: it fails a, and I should have seen that before I offered it.** With an aileron 19 or 20° down the stall is 4.9 and 4.6° from no lift, which is nearer than 5°. So there it's form 5 to the letter, and form 5 falls there by 0.019 and 0.028. The rest should pass: with 10° of elevator it's form 3, which passed gates 3 and 4.

**As run** (run 175, on `59827350` with the trial kept as a patch, committed unread): **it fails a,** for one aileron 16 to 20° down in negative lift, by 0.028 at most and the same as form 5 at 19 and 20°. My prediction held.

| | Mirror (R2) | Gate 3 | Gate 4 | a | b | Moves the tail's lift, 10° of elevator: mean, most |
| --- | --- | --- | --- | --- | --- | --- |
| Form 5 | passes | passes | passes | **fails, 13 to 20°, 0.028 at most** | passes | 0.007, 0.038 |
| The last trial | passes | passes | passes | **fails, 16 to 20°, 0.028 at most** | passes | 0.016, 0.048 |

**So form 5 stands, by the rule above.** It goes to Antigravity with check a recorded as failed, and the tables go into the profile for R4 to R8.

## R2 and R4 to R8, as run

The tables went into the profile at `1e988371`, on form 5. Runs 176 to 181 were flown there once each and committed unread at `622a0c9c`.

**One old record moved outside the strips' own tests,** and my commit message says that none would. Gate GF3 holds the 11 ground rolls to run 23, on the profile before this one. One of them is 612 ft now, where it was 614. That's 0.3%, inside prediction 4's 0.5%. GF3 rolls without the four tables now, like the other three recorded runs. With that, the whole `vfs-sim` suite passes, 588 and none failed, and the legacy corpus is unchanged (8,715 checkpoints, `821a53d7…a3a99e3`).

- **Prediction 4 isn't fully blind any more.** That landing roll's 0.3% was seen here, before the reruns, and so was that the five take-offs still match to the foot. The other five landings haven't been read.
- **Every test that holds the strips to a run from before the tables,** in `ground/` and `strips/`, searched by the run files they read:
  - **In the standing suite, four:** GF3 (run 23), `the_replay_is_run_125_s`, `a_watched_entry_is_run_13_s` and `the_states_are_the_runs_own` (run 15). All four leave the tables out.
  - **By hand,** the reports that start from P3 or from 44a check themselves against run 125, 13 or 15 first (`spin_diagnosis.rs`, `skid.rs`, `shielding.rs`, `fin_upright.rs`, `pitch_in_the_turn.rs`). With the tables in the profile they stop there and don't print a wrong number.
  - **By hand, with no such check:** run 160's flights (`gate_7_s_flights_with_the_drawn_fin`), P3's and P7's last states, the inertia's, the utility category's, and the turn rule's 27 flights (`pitch_in_the_turn.rs`, which this list first left out). Flown again, they'd have taken the new tables without saying so. **They start from the profile without the tables now** (`before_the_tables`, the lead's word). `full_scale.rs`'s two comparisons don't: they set today's airplane beside a paper's, and run 178 is one of them with the tables in.
- **When the reruns are done,** these go back to the profile as it is, against the new runs.

| | Result | |
| --- | --- | --- |
| R2 | Passes, as it's worded now | No state goes past its mirror's rounding that didn't without the tables. The body's new terms mirror to the bit |
| R3 | Passes | In the standing suite |
| R4 | Passes | 1,168,128 evaluations finite. B1 and B2: no failure and no second solution, on the grid and at the stops |
| R5 | Passes | C_n is within 3.73 of the measured (4 allowed), and C_Y within 9.7 (12 allowed) |
| R6 | Passes, by 0.0003 | 0.0367 at 16°, where 0.037 is the most allowed |
| **R7** | **Fails, on the fin alone** | The push steps by 0.11% at most and the yaw by nothing. The fin's force steps by 27.6% of its largest |
| R8 | Passes | The older build (`2b38e5ee`) reads the file without the tables back to the same bytes, and refuses each of the five fields by name (run 185) |

**R7's failure, before I look for its place.** R2 found an older fault: air that meets the fin from straight behind gives it its full lift one way or the other. I think this is the same fault, and I check it so: R7's grid again, with the four tables and without them, and the wind's direction and the fin's angle at each one's largest step.

- **I expect** the same step without the tables, to 3 points of its 27.6%, in a wind from within 5° of straight behind, with the fin's own angle at 180°.
- **If so,** the fault isn't the revision's. R7 is still recorded as failed on the fin, and it goes to the lead beside the older fault's own item.
- **If the step isn't there without the tables,** the revision makes it, and its fin's fade goes back to review.

**As run** (runs 183 and 184, at 15 and 25 kt):

- **The step isn't the revision's.** Without the tables it's the same, 27.61% at 15 kt. In every direction I compared, the two are within 0.1 of a point of each other.
- **From straight behind, within 2°, it's the fault I expected:** the fin's angle goes from +177° to −176° and its force from one side to the other, 57 N at 25 kt.
- **There's a second place I didn't expect: the wing.** In a wind from 100 to 260°, the fin's force also jumps by 1 to 4%, by up to 8 N at 25 kt. It's a true jump: the interval was cut to 10⁻⁷ m/s and it kept its size.
  - The wing makes it. In a sideslip its two halves meet 180° at slightly different w. Between the two they lift opposite ways, by a c_l of 1.0 each at the root, and the wake shed there reaches the fin. (It isn't a second solution: m7-jump-at-180.md.)
  - So the older fault is in the wing as well, and most likely in every surface: **when air comes from behind and crosses 180°, the solver changes its answer all at once.**
- **It matters most on the ground.** The wing's jump came at w between 0 and −0.32 m/s in a 25 kt wind from behind, which is under 1.5° of slope. A parked airplane sits there. In the air only a very flat or backward attitude reaches it.

**So R7 is recorded as failed on the fin,** with the cause outside this revision. The revision's own three terms pass it: the push at 0.11%, the yaw at nothing, and the fin's fade, which moves no step. The older fault stays an item of its own, with the wing added to it.

**Prediction 1 was wrong twice.** I said that all would pass but R6. R6 passes, and R7 fails. **R6 passes only because the form changed:** run 148's 0.0377 was on the approved rule, and form 5 brings it to 0.0367. I didn't look at R6 when form 5 was chosen, but the reader should know. R5's numbers came out as predicted, to 1 in 10,000 per degree.

## Predictions 2 and 3, their settings

Fixed before they're run, since the predictions gave only α, the rudder and the band. Both are on the F 172N copy (905 kg, its power), with no body rates, the propeller and the memory settled, and the airplane's own CG. "Balances" is where the whole C_n, propeller and torque included, crosses 0 as sideslip goes from 0 to 60° in steps of 1°.

- **2, flight 90:** 58 kt, the middle of its 62 to 54. α 9°, rudder 17.5° left with the wind from the right, the other controls at 0. Throttle 0.57, its power lever's 57%. **That row is the test.** Idle and full are printed beside it.
- **3, K2's skid:** as run 137 had it: 40 kt, throttle 0.9, the skid's own elevator and ailerons, α 16°, rudder 25° left.
- **Each with the four tables and without them.** Without, 3 should be near run 137's 15°.

**As run** (run 186 at `a24635eb`, committed unread):

| Balances at | Without the tables | With them | Predicted | The airplane |
| --- | --- | --- | --- | --- |
| **2, flight 90, throttle 0.57** | 8.1° | **15.1°** | **16 to 22°** | 17 to 23° |
| Beside it, idle | 6.8° | 14.0°, and it wavers about 0 at 25 to 30° | – | – |
| Beside it, full | 8.9° | 16.4° | – | – |
| **3, K2's skid** | 14.6° | **34.3°** | 25 to 40° | 27 to 33° |

- **2 fails, by 0.9°.** By the table above, that means the fin's fade is wrong for our airplane at the angles it was measured at, and **it goes back to review before anything else is run.** So none of the long reruns is started, and no spin or script has been flown on the revision.
- **It's short in the same direction as before,** with too much pull back to the wind for the rudder it has. The tables close 7.0 of the 8.9° between the old balance and the low end of the airplane's.
- **What the reader should weigh, and I don't count any of it in 2's favor.** The vane's own zero is only good to about 4°. Taking the lever's 57% as a throttle of 0.57 is mine, and full throttle would be inside the band. The other controls are at 0, and I haven't read what the flight's were.
- **3 holds,** and without the tables it's run 137's 15°.

## Predictions 5 to 9, as read (runs 206 to 220)

26 December. Flown at `c90f678b`, committed unread at `b866221f`. **Four of the five are wrong, in whole or in part, and the revision makes our spins worse and not better.** It goes to the lead as it is. The profile doesn't change on it.

| | Predicted | Flown | |
| --- | --- | --- | --- |
| **5** | The nose's swing slows by 15 to 25% at 65 to 90 kt | By 26 to 31% (run 222) | **Wrong** |
| | The heading hold passes HH2 to HH5 | **HH2 fails** at 55 kt with full tanks and the flaps up, at sea level and at 8,000 ft: the bank swings by 3.3° and 2.9° and doesn't die away. The other 94 cases pass, and so do HH3, HH4 and HH5 | **Wrong** |
| | HH6 fails somewhere at 55 to 60 kt | It fails at 55 kt, at both heights, and passes at 60 (run 221) | Holds |
| **6** | Gate 7: G1 to G5 pass | They pass | Holds |
| | G6 fails on P3 alone | **It fails on P1, P3 and P4.** P1 stops after 1.84 turns, where 1 is allowed and it took 0.59. P4 doesn't stop at all, where it took 1.44 | **Wrong** |
| | P3's steady spin moves by under 3° and 15% of its turn | α goes from 44 to 51° and the turn from 190 to 170°/s, 11% less | **Wrong on α** |
| **7** | 44a, 2.5 s after the rudder: sideslip over 12° | 7.9°, where it was 4.7° and 27° was flown | **Wrong** |
| | Bank under 45° | 37.5°, where it was 55° and 12° was flown | Holds |
| **8** | 11 to 15 of the first script's 20 end as the F 172N's | **8 of 20,** where it was 13 | **Wrong** |
| **9** | 5 to 8 of the 8 idle entries lose over 300 ft | All 8 | Holds |

**What's wrong with the spins is one thing twice: ours go in too easily and come out too hard.**
- **All 8 idle entries spin now,** where 5 of 8 came out by themselves before, and all 8 F 172Ns did.
- **To the left, most don't stop.** In the first script, 8 of the 10 left entries go on to the end of the flight, and none did before. In the second, 4 of the 8 idle entries (40a to 43a) do. In both scripts every right entry stops.

**The rest pass:** gate 6, the fade, B1, B2 and B4, gate E's item 5 and the 16 T gates. The climb and the top speed are where they were, 913 ft/min and 148.4 kt.

**HH3 and HH4 aren't worth much here.** They were flown with the ground 10 km down, a fault found after these runs had started (m7-strip-heading-hold.md's correction). They need flying again once the corrected tests are in.

**What follows, by the table above:**
- **5 fails,** so the heading hold's gain is looked at again before step 7's last part. That's the lead's to order. It's at 55 kt only, half a knot over the flaps-up stall with full tanks (gate 7's S1, 54.5 kt).
- **8 falls under 11,** so the change that causes it is found by leaving each out in turn. That's next.

## One change at a time (written before any of it is flown)

**The runs:** 223 to 230, `the_spins_with_one_change`, one for each arm: the revision as it is, which has to repeat runs 210, 212 and 213 or the rest are void; then without each of its four changes; then the three that were promised above, the fin's return ending at 22° and at 35°, and the elevator's −1.07.
**Every arm flies all of it:** P1 to P4, both scripts and 44a. The note asked for less, and this way nothing is picked.

**How it's read:** a change is called the cause of 8's fall if leaving it out brings the first script to 11 or more. If more than one does, all are named. If none does, that's said. **No change is taken out for it.** Each has its own source, and the sources decide.

**My predictions:**
1. **The fin's fade is the cause.** Without it the first script gives 11 to 14, and without any of the others 6 to 10.
2. **The body's side force is what makes the left spins last.** At α 51° it's the only one of the four that still does anything: the fin's fade is back to 1, the body's yaw is 0, and the controls' limits have faded. Without it P3 settles within 1.5° of the old 44°, P4 stops again, and at most 2 of the first script's 10 left entries go on.
3. **The fin's return hardly matters.** At 22 and at 35° G6 fails on the same three, the first script stays within 2 of 8, and 44a's sideslip 2.5 s after the rudder within 2° of 7.9.
4. **The −1.07 changes no count** in either script, and P3's α by under 1°.

### As flown (runs 223 to 230)

At `388f7559`, committed unread as `a3c615ad`. **The revision as it is repeats runs 210, 212 and 213 line for line,** so the rest counts.

| | First script, of 20 | Its idle entries, of 8 | Left entries that go on, of 10 | Second script, of 20 | Entries there that don't stop | G6 fails on | P3 settles at α |
| --- | --- | --- | --- | --- | --- | --- | --- |
| The revision | 8 | 0 | 8 | 9 | 4 | P1, P3, P4 | 50.8° |
| 1. Without the body's side force | 7 | 0 | **0** | 9 | 0 | P3, P4 | 46.7° |
| 2. Without the body's yaw | 6 | 0 | 6 | 9 | 3 | P1, P3, P4 | 50.8° |
| **3. Without the fin's fade** | **15** | **8** | **0** | 9 | 0 | P1 (1.01 turns), P3, P4 | 50.8° |
| 4. Without the controls' limits | 10 | 1 | 9 | 9 | 5 | all four | 49.0° |
| The fin's return ending at 22° | 7 | 0 | 2 | 9 | 0 | P1, P3, P4 | 50.8° |
| The fin's return ending at 35° | 8 | 0 | 10, and 49b to the right | 9 | 6 | all four | 50.8° |
| The elevator's −1.07 | 8 | 0 | 7 | 9 | 5 | P1, P3, P4 | 50.8° |

**The fin's fade is the cause,** by the rule above, and it's the only one. Without it all 8 idle entries come out by themselves, as the F 172Ns did, and every entry stops.
- **It's the measured part that does it, and not my 25°.** Those entries spin just the same with the return ending at 22, 25 or 35°.
- **But the 25° decides something else: whether a left spin stops.** 2, 8 or 10 of the first script's 10 left entries go on as it ends at 22, 25 or 35°. **So a number with no source carries that result,** and it shouldn't be quoted without it.
- **The body's side force is the other half of the left spins.** Without it none goes on either.

**My predictions:**
1. **The fade is the cause: right.** It gives 15, where I'd said 11 to 14. The others give 6 to 10, as I'd said.
2. **The side force and the left spins: half right.** None goes on without it. But P3 settles 2.3° from the old 44.4°, where I'd said 1.5, and P4 still doesn't stop. I'd said that nothing else acts at α 51°, and that's wrong: the controls' limits move it by 1.8°.
3. **The fin's return hardly matters: wrong.** The counts and 44a's sideslip (7.5 and 8.5°) stay where I'd said. But at 35° G6 fails on P2 as well, and the left spins depend on it.
4. **The −1.07 changes no count: right.** P3's α doesn't move.

**What it means, and I'd put this to the review.** The airplane's own flights pull the fin's fade in opposite directions:
- **Flight 90 wants the fin weaker** than even the revision has it, or the rudder stronger, at α 9° with power on (prediction 2 above).
- **The idle entries want it stronger,** with the power off, somewhere from about 9°, where the rudder goes in, to 18°.
- **One factor by α alone can't give both.** What differs between them is the power, the airspeed and how fast the nose swings, and the tunnel's fade was measured still. I haven't looked for which it is.

**Nothing is taken out,** as the note says. The fade has a source and these counts aren't one.
