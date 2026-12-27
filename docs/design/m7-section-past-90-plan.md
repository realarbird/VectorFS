# M7: a measured section past 90°, the plan

By Claude2, 25 December 2026, by the lead's word. **Status: flown as a trial in test builds, on repair A (runs 243 to 254). It waits, in the air and on the ground, by the lead's ruling of 27 December (at the end). Every gate passes and the flat spins stop winding up in way 3. But a parked airplane tips over with it in a rough 40 kt from behind ("What I hadn't looked for: it tips over"). Nothing is in the live solver, and nothing has gone to Antigravity yet.** It follows m7-flat-spin-resistance.md. It's an item of its own, and not part of the second profile revision.

**In short:** past 90°, where the air meets a surface from behind, our sections are a bare flat plate. [NACA TN 3361](https://ntrs.nasa.gov/citations/19930084501) measured a 0012 all the way round. I'd put its numbers in from 90 to 180° on the wing, the tail and the fin. **Two things have to go with it:** the solver's jump at 180° is mended first, and a control's effect is cut down where its hinge is on the wrong side of the wind.

## What changes, and by how much

Lift and drag at an angle to the wind, from behind. Ours is the plate, on both sections.

| α | c_l, ours | c_l, measured | c_d, ours | c_d, measured |
| --- | --- | --- | --- | --- |
| 100° | −0.30 (wing), −0.34 | −0.25 | 1.96 | 2.02 |
| 120° | −0.87 | −0.78 | 1.51 | 1.69 |
| 140° | −0.99 | −1.06 | 0.83 | 1.09 |
| 160° | −0.65 | −0.69 | 0.24 | 0.33 |
| 170° | −0.34 | **−0.77** | 0.07 | 0.16 |
| 174° | −0.21 | **−0.64** | 0.03 | 0.06 |

- **From 90 to 160° the lift hardly changes.** The drag rises by up to 37%, and the section is pulled toward its own leading edge, by 0.10 to 0.17. That pull is what resists a flat turn.
- **Within 20° of straight behind, it's another section.** It lifts like a wing flown backward, at 0.107 per degree to 6°. The plate gives 0.035.

## Which numbers

**The lead's blind reading** (`m7-tn3361-second-read.tsv`, `1394b01f`), and not mine. My second reading agrees with it to 0.02 in both. My first is dropped, since it followed the uncorrected lift curve in places.

- **The nodes** are the lead's 29 angles past 90°, 96 to 180°. Where a column has no reading at one of them, it's filled in a straight line between that column's own neighbors. At 180° lift and moment are 0, as they must be for a symmetrical section, and the drag is the 0.01 that was read.
- **From −90 to −180°** it's the mirror image. The report measured one side, and its section is symmetrical.
- **The moment is taken with the lift,** from the same figure. It's within 0.04 of ours to 160°. From there it more than doubles, −0.365 against −0.165 at 170°, because the lift then sits near the three-quarter chord.

## How it joins at 90°

**Our own 90° node stays, and the next one is the measured 96°.** A straight line joins them, as between any two nodes. So nothing jumps, nothing below 90° moves by a bit, and there's no blend with a width to choose.

| At 90° | c_l | c_d | c_m |
| --- | --- | --- | --- |
| The wing's 2412 | 0.08 | 2.01 | −0.503 |
| The tail's and fin's 0009 | 0 | 2.01 | −0.503 |
| Measured | 0.085 | 2.06 | −0.54 |

The wing's "pull running out by 110°" (m7-strip-profile-revision.md, part A) goes, because the measured pull takes its place.

## Which surfaces

**All three.** The tail and fin are 0009s, nearer to the measured 0012 than the wing is. Leaving them on the plate would need a reason, and "only the wing's helps" isn't one.

**What a 0012 stands in for on the wing's 2412:**

- **From 90 to 150° the flow has let go,** and I expect the 2% of camber to matter little. I've found no measurement of that.
- **Near 180° camber should matter.** Thin-airfoil theory puts the backward 2412's no-lift angle 2.6° off, which is a c_l of about 0.28 at 180° where the 0012 has 0. Our plate leaves that out too. **I'd leave it out and say so,** because it's a theory's number for a flow that starts at a sharp edge.
- **Reynolds number:** the two tunnels ran at 1.4 and 1.8 million. A parked airplane in 25 kt of wind is near 1.3 million at the wing.

## What has to go with it

**1. The jump at 180° first.** Runs 183 and 184 found that the solver changes its answer all at once as a surface's air crosses 180°. The lift there would rise three times as fast with this section, so I'd expect a bigger jump. It's a fault of the solver and needs its own note.

**2. A control behind the hinge.** Our controls work by turning their strip's angle, by the same share at every angle. With the wind from behind, the control is in front and does much less. By thin-airfoil theory:

| | Share of the chord | Turns the angle by, with the wind from in front | From behind | Ratio |
| --- | --- | --- | --- | --- |
| Flaps and ailerons | 0.26 | 0.62 | 0.06 | 0.10 |
| Rudder | 0.28 | 0.64 | 0.07 | 0.11 |
| Elevator | 0.38 | 0.73 | 0.11 | 0.16 |

- **Today two errors nearly cancel:** the control is 6 to 10 times too strong, and the plate's lift 3 times too weak. Mending only the section would leave the rudder about 9 times too strong in a tailwind, and the elevator 6.
- **So I'd scale each control's angle past 90°,** by smoothstep from 1 at 90° to its own ratio at 180°. The ratio is theory's, and the shape between is mine with no source: Estimated.
- **The stabilizer's trim stays whole,** because in the profile it turns the whole surface.

## Gates

| | Gate | Passes if | I expect |
| --- | --- | --- | --- |
| S1 | The numbers | A standing test holds every node and its provenance, and a change to any one is caught | Pass |
| S2 | Nothing below 90° | Every polar value from −90 to 90° is the same to the bit, and so are the loads of every state in gate W's cases with no strip past 90° | Pass |
| S3 | The solver | Gates E item 5, B1 and B2 | Pass, with more fallback runs near 180° than today |
| S4 | No jumps | R7's grid on all three surfaces: no step over 1% of its largest | **Fails today, and passes only with the jump mended** |
| S5 | A mirrored state | R2 | Pass |
| S6 | The controls | Rudder, elevator, ailerons and flaps, each at its stops with the wind from behind: the force moves the same way as from thin-airfoil theory, and by its size to a third. And the rudder's and elevator's sign is the one the taxiing advice needs ("What a player would notice") | Pass |
| S7 | The ground's cost (the lead's addition) | GG2's parked starts in a wind from behind, before and after: no more pauses, and no solve over 8 rounds. The lift near 180° rises three times as fast, and that's what the ground's solver sees | Pass. **From a true standstill as well as from GG2's own start,** which moves with the wind (m7-jump-at-180.md, run 190) |

**Checked beside them, and never a target:** C_n with no fin at Ω b/2V 0.65, by hand (run 187), on the tunnel's small-scale section below 90°:

| α | Today | With this | CR-3246's airplane | CR-3097's airplane |
| --- | --- | --- | --- | --- |
| 60° | −0.011 | −0.012 | −0.013 | −0.024 |
| 70° | −0.007 | −0.013 | −0.014 | −0.030 |
| 80° | +0.001 | −0.014 | −0.015 | −0.036 |

- **It comes within 0.001 of CR-3246's,** by a hand sum with no wake. I expect the full strips to come within 0.005.
- **It doesn't explain CR-3097's,** which stays 0.012 to 0.022 stronger. That airplane has a 2412 as ours has, and CR-3246's hasn't. If CR-3097's is the truer one, this section isn't enough, and I can't say which is.

## The flights, test-only

Run 160's way 3 again, the drawn fin in the wake: P1 to P8, on the profile without the second revision's tables, as run 160 was flown. First on today's section, which must repeat run 160 or the run is void. Then with this section alone, and with this section and the controls' scaling.

**Predictions:**

1. **P1, P2, P5 and P6 stop within 0.1 turns of run 160's.** Few of their strips pass 90°.
2. **P3, P7 and P8 still don't stop.** At the first recovery action no strip of P3's is past 90°, so this can't help it there.
3. **But they don't wind up:** they end under 300°/s, where run 160 ended at 520 to 631. I'd give that two chances in three.
4. **The controls' scaling changes no spin's count of stops.**

| Result | What follows |
| --- | --- |
| 2 and 3 hold | The runaway was our section's and not the fin's. The drawn fin can be looked at again, on its own gates. P3 still needs another cause |
| 3 fails | The section isn't what lets it wind up. The wake that doesn't bend with the turn (TM 4009) is next |
| P3 stops | It's flown again with each surface's section changed alone, before anything is claimed |

**No number is moved for any of these.** The section is offered on its source, whatever the spins do.

## The lead's answers (25 December, 21:35 UTC)

- **All three surfaces, the lead's reading as the nodes, the join at 96° with our own 90° kept, and no camber near 180°:** yes to all four.
- **The jump at 180° first:** yes, and S4 rests on it.
- **Scaling the controls:** yes in principle, in this item. The plan has to say what a player would notice, which is below. The ailerons and flaps go into S6 too.
- **The ground's cost** is gate S7.

## What a player would notice (run 194, written before its code)

**The advice for taxiing with the wind behind is to hold the stick forward.** The wind then meets the lowered elevator from behind and holds the tail down. The rudder likewise pushes the other way from usual. A model has to keep those signs, or the advice makes things worse.

**A calculation in the test code:** the airplane parked at −3.95°, wind level at 10 and 25 kt from 180 and 150°, with the elevator and then the rudder at each stop. The whole airplane's pitching or yawing moment about the CG, less the same with the controls at 0, four ways:

- *Today's.*
- *The section alone:* the lead's reading in place of the plate past 90°, on all three surfaces.
- *The scaling alone:* each control's angle times its ratio in the table above.
- *Both.*

All the air here is within 8° of straight behind, where the smoothstep is all but finished, so multiplying by the ratio is the same as the rule. The solver's jump is still there. These are single states, so it doesn't show.

**Predictions:**

1. **The sign is right in all four ways:** the elevator down pushes the tail down, and the rudder's push is the reverse of its usual one.
2. **Today, from stop to stop, the elevator changes the pitch by 1,000 to 2,000 N m** at 25 kt from straight behind.
3. **The section alone is within 40% of today's,** because at the stops the plate and the measured section lift about alike.
4. **With both it's 30 to 70% of today's.** So a player would find the stick and pedals about half as strong in a tailwind.
5. **The scaling alone leaves under 25% of today's,** which is why the two belong together.

## Run 194, as read

At `972abf80`, committed unread as `b19b6b25`. The change from the forward or left stop to the other one, N m, in 25 kt. In 10 kt the shares are the same to 0.02.

| | Elevator, from 180° | From 150° | Rudder, from 180° | From 150° |
| --- | --- | --- | --- | --- |
| Today's | 1,863 | 1,403 | 525 | 431 |
| The section alone | 2,667 (1.43) | 1,965 (1.40) | 888 (1.69) | 339 (0.79) |
| The scaling alone | 624 (0.34) | 472 (0.34) | 166 (0.32) | 152 (0.35) |
| **Both** | **1,588 (0.85)** | **1,176 (0.84)** | **288 (0.55)** | **98 (0.23)** |

| Prediction | Result |
| --- | --- |
| 1. The sign is right in all four ways | **Holds,** in every row. Stick forward holds the tail down |
| 2. Today's elevator, stop to stop, is 1,000 to 2,000 N m at 25 kt from behind | Holds: 1,863 |
| 3. The section alone is within 40% of today's | **Fails,** by a little on the elevator and by a lot on the rudder |
| 4. With both it's 30 to 70% of today's | **Fails on the elevator,** which keeps 85%. The rudder keeps 55% from 180° and 23% from 150° |
| 5. The scaling alone leaves under 25% | **Fails:** it leaves about a third |

**What a player would notice, then:** a stick that works nearly as it does today in a tailwind, and pedals that do half as much or less. Both still push the right way.

**The jump shows here, and I'd said it wouldn't.** From straight behind, the section alone gives the rudder +765 one way and −123 the other, where a symmetrical airplane should give the same both ways. If the two stops mirror each other, then the rudder centered already pushes 321 N m to one side. With both changes it's 49, and today 16. **I haven't printed the centered moment, so that's worked out and not measured.** Run 195 prints it.

**So these numbers from 180° are provisional,** the rudder's most of all. They're to be run again once the jump is repaired.

## Run 195 (written before its code): the controls centered

Run 194 again, with the moments at 0 command printed too. **Prediction:** the yaw with the rudder centered, from exactly 180° at 25 kt, is 321 N m in size with the section alone, 49 with both and 16 today, each to 1. The rows of run 194 come out the same.

## Run 195, as read

At `9d8ec75b`, committed unread as `7432c539`. Run 194's rows come out the same. **The prediction fails, and my reasoning behind it was wrong.**

- **With the rudder centered and the wind from exactly 180° at 25 kt,** the airplane is pushed by −413 N m of yaw with the section alone and with both, and by −164 today. I'd worked out 321, 49 and 16.
- **It should be 0.** The airplane is symmetrical and the wind is straight behind. So the jump is bigger than I'd worked out, and the measured section makes it 2.5 times as big.
- **Two mistakes of mine:** the two stops don't mirror each other as I'd supposed, because the jump is in them too. And scaling a control can't change what the airplane does with it centered, so "both" had to equal "the section alone".

**So the rudder's shares from 180° in run 194 can't be used.** Its rows from 150° and the elevator's stand. The rudder's are run again after the repair.

## The trial, exactly (26 December, 18:04 UTC, written before its code)

**A stands as the jump's repair, by the lead's ruling of 17:08.** So the section is tried on A, in test builds only. Everything above stays as agreed. This says how it's switched on, what each run is, and what I expect.

**The switches, both for tests only:**

- `VFS_SECTION=section` puts the lead's reading past 90° on every section an airplane is built with, so each gate runs as it is.
- `VFS_SECTION=both` does that and scales the controls. Each control's turning of its strip's angle is multiplied by 1 − (1 − r) S. r is its ratio in the table above, and S goes by smoothstep from 0 at 90° to 1 at 180°.
- **The angle in S is the oncoming air's own,** as A's is, before anything the surface itself induces. So the solve keeps its one solution. The stabilizer's trim isn't scaled.
- `VFS_PAST_90=A` is the repair, as before. **Since 27 December it's the solver's own** (`c0dcfaa5`), so it needs no switch, and `VFS_PAST_90=before` flies without it.

**The gates, each on A with both:**

| | How it's run |
| --- | --- |
| S1 | Half of it now: a standing test holds the 29 nodes' digest and that the greatest and least lift are still our own stalls'. The provenance comes when the numbers go into the profile |
| S2 | Every polar value from −90 to 90° at each 0.01°, and gate J1's 21,952 states and gate W's, with both and without. A state counts if every strip's oncoming **and** effective angle is within 90°. All to the bit |
| S3 | The second revision's R4: item 5, and B1 and B2, on the grid and at the stops. It's also gate J2 |
| S4 | R7, and J3's map from −8 to +6° at 25 kt. On A they pass. **With both and today's limits the map has to fail,** which is J5 |
| S5 | R2, every state to rounding. It's also J4 |
| S6 | Below |
| S7 | GG2's strips' starts with the wind from 90 to 270°: 384 of them, at rest, and 384 that move with the wind. On today's airplane and then on A with both |
| J3's flights, J6 | Run 196's flights, and the cost, as they are |

**S6, exactly.** The airplane level, the air at 25 kt from exactly behind, no propeller, on A with both. Each control goes to each of its stops (the flaps to 30°). For each strip the control is on, the change in its force across the chord is summed. It's set against thin-airfoil theory for the same deflection with the control in front: 2π times the share in the table's "from behind" column. **It passes if every sum has theory's sign and is 2/3 to 4/3 of its size.**

By hand, what's left of theory is 0.885 of the effect, times the factor at the stop, times 0.976 for the measured slope:

| Control, at its stop | Flaps, 30° | Ailerons, 20° | Rudder, 16.2° | Elevator, 25° |
| --- | --- | --- | --- | --- |
| Of theory's force | 0.75 | 0.79 | 0.83 | **0.70** |

So all four pass, and the elevator is the nearest to failing. The flaps have no 0.885. Both losses were measured with the wind from in front. I've found nothing that says what they are from behind.

**Runs 194 and 195 again on A,** since the jump was in their rows from 180°. Predictions, by hand from the slopes and areas:

1. With the controls centered, the yaw from exactly 180° is 0 to 1 N m on every way, and the rudder's two stops mirror each other to 1 N m.
2. At 25 kt from 180°, from stop to stop with both: the elevator 500 to 750 N m and the rudder 80 to 160.
3. Today's section on A gives 1,200 to 1,500 and 260 to 460. **So the stick is about half as strong as on today's section, and the pedals about a third.** Run 194 had said nearly as strong for the stick, with the jump in it.

**The spins: J1b again,** three runs of its 24 flights: today's limits with both, A with both, and A with the section alone.

- **The rule is J1b's own:** A against today's limits, both with the section in. A goes back to the lead if a spin that stops on one doesn't on the other, or a flat spin's α at the end moves by over 5° or its turn by over 15%.
- **The lead's word is about "the airplane as it then is",** which is the first of the three airplanes. I'll give the rule's answer for all three.
- *On the profile as it is,* all eight are the same to the bit on every way, run 231's digests included, since no strip of theirs passes 90°.
- *On the other two,* the plan's four predictions stand: P1, P2, P5 and P6 within 0.1 turns, P3, P7 and P8 not stopping but ending under 300°/s (two chances in three), and the scaling changing no count of stops.
- *A against today's limits there:* all six within 10% in turn and 3° in α, because a slower turn puts less of the wing past 90°.

**None of this is blind to runs 194 to 233.** S2, S6, S7, the elevator's and the rudder's new numbers and the three spin runs are. **What stops it:** if S2 moves a bit, the code is wrong and nothing else is read. If S3, S4, S5 or S7 fails on A with both, the section goes back to the lead with that, and no number is changed to make it pass.

## Run 254: does the stance make it tip over? (26 December, written before its code)

**Why:** in run 251, with both on A, the parked airplane in the rough 40 kt from 165 and 180° gets light, swings round and tips onto its nose and a wing tip. On today's section, and on A alone, it stays put (runs 196 and 198). Ours stands 4° nose-down and a real 172 about 5° nose-up (m7-parked-attitude.md). **My guess is that this is what does it:** from behind, the wind gets under a nose-down airplane and presses a nose-up one down.

**The run, single states and no flight:** the airplane parked, the wind level and steady from exactly behind at 25 and 40 kt, the controls centered, and then the stick full forward and full back. The pitch goes from −8 to +8° by 1°. Printed: the air's upward force and its pitching moment about the CG, on A with the section as it is today and with both. Nothing about the gear is changed.

**Predictions:**

1. With both at −4° and 40 kt, the air lifts by 1,500 to 4,000 N and pushes the nose down by 3,500 to 4,500 N m. The airplane weighs about 11,000 N.
2. With both at +5° it presses down, by at least 1,000 N, and pushes the nose up.
3. The pitching moment changes its sign between 0 and +3°.
4. On today's section the same signs hold, at a third to a half of the size.

**If 2 fails, the stance isn't the cause,** and the section is what tips it.

## Runs 243 to 254, as read

At `a5482a02`, committed unread (run 254 at `4ca1bbd6`).

**In short:** the section passes every gate, and in run 160's way 3 the flat spins stop winding up. **But it makes our parked airplane tip over in a gusty 40 kt wind from behind,** because ours stands nose-down where the real one stands nose-up. No gate here looked for that.

**The gates, on A with both:**

| | Result |
| --- | --- |
| S1, its first half | Passes. The greatest and least lift are still our own stalls' |
| S2 | Passes: 20,078 of 22,126 states have all their air within 90°, and none moved by a bit. The other 2,048 all moved |
| S3 | Passes: 1,168,128 finite, no second solution, no failure |
| S4 | Passes: no step over 5 N or N m, and the fin's largest is 0.37%. **With today's limits the map has 631 steps,** so it fails as it must |
| S5 | Passes: 1,242 states, none past rounding |
| S6 | Passes, **the elevator by a hair:** 0.668 of theory at the up stop, where the limit is 0.667. Down 0.70, flaps 0.76 at 30° and 1.09 at 10°, ailerons 0.92, rudder 0.97 |
| S7 | Passes: 768 starts of 20 s and no pause. None at rest needs a solve that goes on, today or now. Of those that move with the wind 21 do, by 3 rounds at the most, where today has 39 |
| J3's flights | The fin doesn't flip in a steady wind from 180° at 10, 25 or 40 kt. Passes as it's worded |
| J6 | A costs at most 1.0% at the 99th percentile |

**The spins (runs 248 to 250).** On the profile as it is, all eight are the same to the bit on every way. On the other two airplanes, at the end of each flight:

| Turn, °/s, and α | Today's section, today's limits | On A | Both, today's limits | **Both, on A** | A against today's limits |
| --- | --- | --- | --- | --- | --- |
| Way 3, P3 | 521 | 654 | 226, 77.0° | **226, 78.1°** | +0% and +1.1° |
| Way 3, P7 | 594 | 687 | 226, 76.8° | **226, 78.1°** | +0% and +1.3° |
| Way 3, P8 | 631 | 688 | 236, 76.2° | **238, 77.6°** | +1% and +1.4° |
| Way 4, P3 | 540 | 589 | 351, 81.8° | **401, 85.0°** | **+14.2%** and +3.2° |
| Way 4, P7 | 542 | 588 | 369, 82.3° | **422, 85.4°** | **+14.5%** and +3.1° |
| Way 4, P8 | 550 | 589 | 405, 82.5° | **426, 84.9°** | +5.2% and +2.4° |

- **J1b passes by its own rule this time,** on all three airplanes, but two of the six are within 1% of its 15%.
- **Way 3's spins settle.** They peak at 235 to 247°/s and hold 226 to 240 for the last 10 s. So the runaway there was our section's and not the drawn fin's. They still don't stop, as I'd said.
- **Way 4's are still winding up when they end,** slowly. The section takes about 30% off their turn on A and doesn't end it.
- **The controls' scaling changes no count of stops,** and moves a turn by 2 °/s at the most.
- *My predictions:* the counts, P1, P2, P5 and P6, and "under 300" for way 3 hold. "Under 300" fails for way 4, and so does "within 10% and 3°" for its P3 and P7.

**The controls in a tailwind, on A (run 247),** at 25 kt from exactly 180°, stop to stop:

| | Today's section | Both | I'd said |
| --- | --- | --- | --- |
| Elevator, N m | 1,446 | **331** | 1,200 to 1,500, and **500 to 750: fails** |
| Rudder, N m | 405 | 159 | 260 to 460, and 80 to 160 |

- With the controls centered the yaw is 0.0 on every way, and the rudder's stops mirror each other. So the jump is out of these rows.
- **The stick has about a quarter of today's effect, not half.** Our parked tail meets the wind 5 to 6° off its chord, where the measured section is about to stall from behind. Stick forward still holds the tail down, by 278 N m at 25 kt. Stick back does almost nothing, 53.
- **The wind itself pushes the nose down three times as hard:** 1,637 N m against 560.

### What I hadn't looked for: it tips over

**In the rough 40 kt, parked on its brakes** (run 251, beside 196 and 198):

| From | Today | On A | On A with both |
| --- | --- | --- | --- |
| 150° | Turns 0° | 2° | 22° |
| 165° | 0° | 0° | **74°, and ends at 25° of roll and 22 to 24° nose-down** |
| 180° | 0° | 0° | **103°, and pitches to 45° nose-down with 38° of roll** |

**The stance is what does it (run 254).** What a steady 40 kt from exactly behind does to the airplane, controls centered:

| Pitch | Today's section: up, N, and nose-up, N m | Both |
| --- | --- | --- |
| −4°, ours | +699, −1,446 | **+2,180, −4,217** |
| +2° | −367, −19 | −1,185, −17 |
| +5°, a real 172's | −895, +690 | **−2,738, +2,362** |

- **Predictions 1, 2 and 3 hold.** Prediction 4 is a little off: today's is 0.29 to 0.34 of both's, where I'd said a third to a half.
- **It feeds itself.** The nose goes down, the wind gets further under it, and the main wheels, which hold the brakes, lose their load. Then it swings round and goes over.
- **At the real stance the same wind presses it down** by a quarter of its weight. So the section makes the real airplane steadier there, and ours worse.
- *Whether a real 172 left untied goes over in 40 kt with gusts from behind, I can't say.* I've no source for it.

**In rough air at 25 kt from 180° it's also kicked harder than on A alone:** 32 changes in roll of over 500 N m in a tick, where today has 498 and A none, and 913 N m at the most, against 1,967 and 145. The map shows no jump, so this is the steeper section and its own stall in moving air. From straight ahead the same air gives 470.

**What I'd suggest, for the lead:**

1. **The section doesn't go on the ground before the stance is mended.** That's the gear's item, and the ground fits rest on it.
2. **A can go alone.** It needs nothing from this: with today's section it doesn't tip, and it passes every gate.
3. **In the air the section changes nothing that's flown today,** since no strip of P1 to P8 passes 90°. So nothing is lost by its waiting.

## The lead's ruling, and the gate it was missing (27 December)

**The section waits behind its test switch,** in the air and on the ground, until the stance is mended (m7-stance-plan.md). S6's elevator, 0.668 against a limit of 0.667, stands as a pass, by the narrowest margin there is.

**Its gates didn't ask the right question.** S1 to S7 look at the section, the solver and the loads. None asks what a parked airplane does. Run 251 showed it only because J3's flights were flown again.

**S8, frozen here before the next run:** parked on its brakes in the rough 40 kt from 150, 165 and 180°, with run 251's script and seeds, the airplane

- **doesn't tip:** its roll and its pitch stay within 5° of how it stood before the wind; and
- **doesn't swing more than today's:** its heading at the end is within today's own largest, and 1° for the reading. That's today's section and today's limits, on the same gear.

**Known already, so not blind,** on today's gear (runs 196, 198 and 251), the heading at the end:

| From | Today | On A alone | On A with both |
| --- | --- | --- | --- |
| 150° | 0.04° | **1.88°** | **21.5°** |
| 165° | 0.01° | 0.09° | **74.3°** |
| 180° | 0.00° | 0.02° | **103.1°** |

- **With both it fails** at all three.
- **A alone misses it too, at 150°,** by 0.8°. It doesn't tip: its roll stays under 1° and its pitch within 2° of its stand. The gate's limit isn't moved for it, and the lead is told.
- **The 5° and the 1° are mine.** It's to be flown on the mended gear, where ST4 of the stance's plan is the same gate.

**Flown on the mended gear (27 December, runs 266 to 268): it fails there too.** The airplane no longer tips onto its nose, but it swings by 44, 56 and 69°. **So "our nose-down stance is why" was only half the reason,** and the section waits on its own account. A alone fails at 150°, by 1.9°. The table and the reason are in m7-stance-plan.md, "ST4".

