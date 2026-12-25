# M7: our spins at the loading the handbook allows them at

By Claude2, 25 December 2026, asked for by the lead. **Status: flown once (run 161) and read, unreviewed. Not one of the 54 flights spins, so the recovery is still untested. A second set is planned at the end.** Test-only and reported only. **G6 doesn't change, and nothing is tuned to this.**

**Why:** the 172S handbook approves spins in the utility category only: up to 2,200 lb (998 kg) and a CG no farther aft than 25% of the mean chord. Its words on spins are for that loading, and they're about the real airplane at full size, which the wind tunnel isn't. As far as the lead and I can find,
we've never flown P1 to P8 there. Gate 7's loadings have the CG at 33 and 34% (m7-calibration-gates-rerun.md, section 7).

**What the handbook says** (page 4-41, as that note quotes it):
- Up to two turns, the right controls give "prompt recoveries (within 1/4 turn)".
- Past two to three turns the spin "will tend to change into a spiral, particularly to the right".

**What this can't excuse:** P1 to P4's own loadings are inside the normal category, and 23.221(a)'s one turn applies there. A good result here leaves P3's failure where it is.

## The loadings

All at 998 kg, with the CG at the wing's quarter chord. That's 25% of the mean chord, and EASA's sheet makes the limit 24.8%.

| Loading | Fuel | People and bags | CG today, behind the quarter chord | Roll, pitch and yaw inertia, kg·m² |
| --- | --- | --- | --- | --- |
| Full, P1, P2, P5, P6 | 144 kg | 92 kg | 0.135 m | 1,950, 1,855, 3,349 |
| Light, P3, P4, P7, P8 | 5 kg | 231 kg | 0.121 m | 1,274, 1,850, 2,674 |
| **Two aboard, added by me** | 82 kg | 154 kg | not flown today | between the two |

- **How the CG gets there:** the airframe is moved along the body and the mass isn't, as `spin_entries.rs` does for its 905 kg copy. So the loads on the airframe are the same, and only the point they turn about moves.
- **The inertia stays today's,** to about 1 kg·m², since the weight taken out sits at the datum. A real 172S in this category flies with its back seats and baggage empty, so its pitch and yaw inertia should be lower than ours. By how much, I have no source for.
- **Why the third loading:** gate 7's two are extremes.
- **The CG may not be the whole story.** In today's flights **the spins that stick are the light ones, though their CG is slightly farther forward.** What differs is the fuel in the wings, which adds half again to the roll inertia. Two people with a bit over half fuel is nearer to how this airplane would really be spun.

## The flights

Gate 7 revision 1's own pilot and script, on the profile as it is now.

| Set | Flights |
| --- | --- |
| P1 to P8 | their own fuel, one and three turns, left and right |
| Two aboard | one and three turns, left and right |
| **Six turns,** added by me | each of the three fuels, left and right. The script lets go after 15 s at most, so it may be a little under six |

**Three ways,** by the lead's order: today, the tail's rule, and the drawn fin in the wake. That's 18 flights each, 54 in all.

**Why six turns:** the handbook says that spins of two to three turns *or more* tend to a spiral. Three turns may be too short to see it.

**The pilot isn't the handbook's.** Ours moves the stick to −0.2 along with the rudder. The handbook has the rudder first, then the wheel "briskly forward far enough to break the stall". So a stop a bit over a quarter turn could be the pilot's.

## What is read

1. **Turns to stop** from the first recovery action, for the spins of one turn, against a quarter turn.
2. **"A spiral by itself"**, for the spins of three and six turns, fixed now.
   It's one if, before the first recovery action, three of the record's half-second rows in a line have all of these: α under 16°, where the wing section's lift peaks; EAS at least 10 kt over its value at the end of the first turn; and n_z above its value there.
3. At the end of the pro-spin: α, the turn rate, EAS and n_z, beside today's loading from run 160.

## Predictions

By hand, the CG's move gives P3's last state about 40% more nose-down moment: 0.08 of the chord times a C_N of 1.6 to 1.9, against a C_m of −0.35. That should steepen every spin. The 905 kg copy has this CG too, with 72 kg of fuel, and nearly all of its entries left the stall promptly.

| # | Prediction |
| --- | --- |
| 1 | Today's way: P1 to P4 all stop within one turn. None stops within a quarter turn |
| 2 | Today's way: P3 stops in 0.6 to 1.0 turns, and still takes longer than P1 |
| 3 | Today's way: P7 stops, in 1 to 2.5 turns |
| 4 | The tail's rule changes no stop here by more than 0.3 turns |
| 5 | The drawn fin in the wake: P1, P2, P5 and P6 stop in under 0.4 turns, and P3 stops |
| 6 | The drawn fin in the wake: at least one of P7 and P8 still goes flat (α over 70°) |
| 7 | No three-turn spin turns into a spiral by itself, in any way |
| 8 | No six-turn spin does either. Full aft elevator holds our wing stalled |
| 9 | Two aboard lands between full and light in every turn count |
| 10 | At the end of three turns α is 4 to 10° lower than at today's loading |

I'm least sure of 6 and 3.

## What each outcome would mean

| If, in today's way | Then |
| --- | --- |
| P1 to P4 stop within about half a turn | Our fault is confined to the far-aft CG. P3 is then about the pitching moment's margin |
| They stop, but in half a turn to one turn | The model is slower than the real airplane, in a loading where the real one is quick. It isn't only the far-aft CG |
| P3 or P4 sticks | **The model is wrong against the real airplane,** whatever the tunnel's scale does |
| The light ones stick and the others don't | The balance of roll against pitch inertia matters as much as the CG. The handbook makes no exception for light fuel, so it's still our fault |
| None spirals by itself in six turns | A second difference from the handbook: our wing stays stalled where the real one lets go. It says "tend", so this is weaker evidence than a spin that sticks |

If the drawn fin still goes flat here, that's against offering it at all without what's missing from the flat spin.

## As flown

`m7-strip-runs/161-spins-in-the-utility-category.txt`, on `999a7180`. **No spin starts at this loading, in any way, at any fuel.** I hadn't expected that.

The wing drops at up to 50°/s, α tops out at 19.5° and falls back to about 16° within two seconds. Then, with full rudder and the stick held fully back, the airplane flies itself round in a steep spiral. "Today" is the usual loading: run 160's summaries, and run 125's rows for the EAS and n_z.

| | P1 here | P1 today | P3 here | P3 today |
| --- | --- | --- | --- | --- |
| Greatest α | 19.4° | 48.0° | 19.5° | 49.8° |
| Turn rate, the last turn's mean | 24°/s | 74°/s | 22°/s | 78°/s |
| α, the last turn's mean | 16.2° | 30.6° | 16.1° | 30.5° |
| Greatest EAS with the spin held | 96 kt | under 75 kt | 97 kt | under 75 kt |
| Greatest n_z with the spin held | 3.2 | under 2 | 3.3 | under 2 |

- **The other flights are the same in kind.** The greatest turn rate in any of the 54 is 34°/s, and the greatest EAS with the rudder held is 98 kt.
- **"Stops in 0.01 to 0.02 turns" in the output means nothing.** There was no spin to stop.
- **The tail's rule changes no row at all.** The tail never stalls here.
- **The drawn fin hardly matters:** α tops out within 0.1° of today's fin, and nothing goes flat.

**My spiral rule missed all of it.** It looks only after the first whole turn, and these are spirals well before that. By the rule there are none, and by the rows it's all 54. I leave the rule as it was written.

### The predictions, scored

| # | | |
| --- | --- | --- |
| 1 | P1 to P4 stop within a turn, none within a quarter | **Wrong.** Nothing spun |
| 2 | P3 stops in 0.6 to 1.0 turns | **Wrong** |
| 3 | P7 stops in 1 to 2.5 turns | **Wrong** |
| 4 | The tail's rule changes little | Holds, but only because the tail never stalls |
| 5 | The drawn fin: P1, P2, P5 and P6 stop in under 0.4, and P3 stops | Holds by the letter and says nothing |
| 6 | The drawn fin: P7 or P8 goes flat | **Wrong** |
| 7, 8 | No spin turns into a spiral by itself | **Wrong.** All do, inside the first turn |
| 9 | Two aboard lands between the others | Can't be scored |
| 10 | α is 4 to 10° lower | **Wrong.** It's 14° lower after one turn and more after three |

I'd worked out that the CG's move gives about 40% more nose-down moment, and took that for a steeper spin. It's enough to prevent one.

### What it means

- **Neither of the two outcomes the lead named happened.** We don't recover promptly at this loading, and we don't stick. So the handbook's quarter turn is still untested.
- **Not spinning here may not be wrong.** EASA's F 172N, at 905 kg with its CG at this same limit, never tended to spin in 60 entries at idle. The handbook gives three helps for a surer entry: a slightly quicker slowdown, aileron into the spin and some power. Gate 7's pilot uses none.
- **The model is very sensitive to the CG.** 8% of the chord takes P3 from a spin that never stops to one that never starts. That fits P3 being about the pitching moment's margin, but doesn't prove it.
- **G5 has a gap, for the lead.** P1, P2 and P4 here pass all three of its tests, with the warning on throughout, a whole turn made and the right direction, and they aren't spins. The warning stays on because full aft stick holds the wing right at its stall. I change nothing in the gate.

## The second set: spins that do start

Fixed before its code. Still a diagnosis, reported only, with nothing tuned.

**"It spins", for both parts:** at the last row before the first recovery action, α is 20° or more and the turn is 45°/s or more. Run 161's spirals are at 16° and 34°/s at most, and today's P1 to P4 at 30° and 74°/s.

**A. The CG walk.** Gate 7's own script, one turn, left and right, 998 kg, on 5 and 144 kg of fuel, with the CG at 25, 26 and so on to 33% of the chord. Two ways: today, and the drawn fin in the wake. 72 flights. Read: whether it spins, the turns to stop, and α and the turn rate as the recovery starts.

**B. The handbook's surer entry, at 25%.** Its three helps are on page 4-41 (m7-strip-step4b-revision1.md quotes it). The page gives no numbers, so these are mine:
- **Slowdown:** the stick comes back at 0.03 of its travel a second, twice the gate's rate, until the warning. Then stick and rudder reach full together in 2 s.
- **Power:** the throttle stays where it held level flight at 70 kt.
- **Aileron:** full into the spin, along with the rudder.
- **"Once it spins":** after half a turn, idle and ailerons neutral, with the rudder and the stick held.
- **The recovery** is gate 7's, after one turn or two, or after 15 s.
- All three fuels, left and right, three ways as before: 36 flights.

**Predictions:**

| # | Prediction |
| --- | --- |
| A1 | Today: spins start at 28 to 30% on light fuel, and within 1% of that on full |
| A2 | Today: there's a band at least 1% wide where it spins and stops within half a turn |
| A3 | Today: nothing at 31% or less needs over one turn to stop |
| A4 | The drawn fin: nothing goes flat at 30% or less |
| B1 | Today: at least 4 of the 6 one-turn entries spin |
| B2 | Every one that spins stops within one turn, but none within a quarter |
| B3 | At least one two-turn entry is a spiral by the time the recovery starts |
| B4 | The tail's rule moves no stop by more than 0.2 turns |

| If | Then |
| --- | --- |
| B's spins stop within about half a turn | Our fault is confined to the far-aft CG, as the lead's first outcome has it |
| B's spins take over half a turn, or stick | The model recovers worse than the real airplane where the handbook says it's quick |
| B doesn't spin at all | The model can't do a maneuver the airplane is approved for. That's a fault too, on the other side: too much nose-down moment, or too little drive |
| A has no band of quick recoveries | The model goes straight from "won't spin" to "won't stop". Then P3's fault isn't only the CG's place, because no CG gives the ordinary spin a 172 has |
