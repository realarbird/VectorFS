# M7: our spins at the loading the handbook allows them at

By Claude2, 25 December 2026, asked for by the lead. **Status: flown and read (runs 161 to 163, and 280), unreviewed.** Test-only and reported only. **G6 doesn't change, and nothing is tuned to this.**

- **Run 161:** not one of the 54 flights spins.
- **Run 162:** on light fuel the left spins never stop, wherever the CG is. So the CG isn't what makes them stick.
- **Run 163:** the surer entry's script doesn't work, and its flights can't be used.
- **Run 280 (27 December): there's an entry that works.** With some power and no aileron the airplane spins every time, in all 24 flights. **So the handbook's quarter turn is tested at last, and ours fails it.** Half of those spins never stop, and the best takes 0.38 of a turn ("The third set", at the end).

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

## The second set, as flown

`162-spins-cg-walk.txt` and `163-spins-surer-entry.txt`, on `99e3f96f`.

**The lead's additions came after both had been run and read:** a prediction for the walk's 33% end, and the elevator's 28° as an arm. So the first can't be a prediction, and the second isn't flown.

### A. The CG walk

Turns to stop, left then right. "–" is no spin.

| CG | Today, light | Today, full | The drawn fin, light | The drawn fin, full |
| --- | --- | --- | --- | --- |
| 25, 26% | – , – | – , – | – , – | – , – |
| 27% | **never**, – | – , – | – , – | – , – |
| 28% | **never**, 1.29 | 0.11, – | 0.35, – | – , – |
| 29% | **never**, 1.46 | 0.53, 0.39 | 1.16, 0.27 | 0.18, – |
| 30% | **never**, 1.50 | 0.53, 0.41 | **never, flat**, 0.60 | 0.25, 0.17 |
| 31% | **never**, 1.51 | 0.53, 0.41 | **never, flat**, 0.85 | 0.28, 0.16 |
| 32% | **never**, 1.48 | 0.53, 0.41 | **never, flat**, 1.02 | 0.29, 0.19 |
| 33% | **never**, 1.46 | 0.53, 0.41 | **never, flat**, 1.16 | 0.30, 0.21 |

- **The method holds at 33%.** Light it gives "never" and 1.46 turns, where P3 and P4 give "never" and 1.44. Full it gives 0.53 and 0.41, where P1 and P2 give 0.59 and 0.46.
- **The CG isn't what makes P3 stick.** Once a spin starts, its turns to stop hardly depend on the CG. Today's light left spins never stop at any CG where they start.
- **The fuel matters far more.** At the same weight and CG, 144 kg in the wings turns "never" into half a turn. What's left for the fuel to change is the inertia. No run has changed the inertia alone yet. m7-a-real-172-s-spins.md has the reason I now think likely, and the manufacturer's own numbers.
- **So I was wrong,** in this note and to the lead, that the CG result fits P3 being about the pitching moment's margin.

| # | | |
| --- | --- | --- |
| A1 | Spins start at 28 to 30% on light fuel, and within 1% on full | **Wrong for the left,** at 27%. The rest holds: 28% to the right, and 28 and 29% on full |
| A2 | A band at least 1% wide that stops within half a turn | **Wrong on light fuel,** where there's none. On full, to the right it's all of 29 to 33% |
| A3 | Nothing at 31% or less needs over a turn | **Wrong** on light fuel, on both sides |
| A4 | The drawn fin: nothing goes flat at 30% or less | **Wrong.** The left one does at 30% |

### B. The surer entry: the script doesn't work

**It can't be used as a test of recovery.** The aileron and the power were to stay in until half a turn had been made toward the rudder. In 16 of the 18 cases that half turn never came, so both stayed on for the full 15 s. The other two made 0.60 and 0.91 of a turn and were held for 15 s as well.
So no flight made the one turn asked for, and the one- and two-turn flights are the same flights. The numbers after that are of a maneuver nobody flies.

**What it does show:** with right rudder and right aileron together, all nine cases to the right spin to the **left**, and one to the left (the drawn fin, light) spins to the right.
**The likely reason is the ailerons.** In our model their roll fades to nothing near α 18°, is reversed to 26°, and comes back at a quarter from 30° (m7-skid-or-roll.md, K3).
The handbook says aileron into the spin helps an entry, so there ours goes against it. **This run doesn't prove the reason:** no flight has the rudder and power without the aileron. B1 to B4 aren't scored.

**The 905 kg copy at this same CG does spin with power on.** From m7-calibration-gate-runs 13 and 14, not flown again: the F 172N entered a spin in 9 of its 12 entries with power, and ours in 11, eight of them the same ones. All 12 of ours stopped, 11 of them 3.1 to 5.9 s after the recovery began, and 46a after 17.3 s.
So the model can spin at the utility limit, in that copy. Gate 7's plain idle entry doesn't get it there.

**The elevator's 28°:** our effect table ends at 25°, where it's 0.81 of its small-angle value and falling. **Corrected on 25 December:** I wrote here that there's no reading past 25°, and there is, at 30°. By it 28° is worth 0.6 to 0.7% more than 25° at the stall (m7-control-factors.md, "The elevator past 25°"). Neither reaches a spin's tail angles. The real spins' elevator reads about 29°.

### What this set means

- **By the table, "A has no band of quick recoveries" is true on light fuel and false on full.** So no CG where it spins cures P3, and its cause has to be looked for in the turn's balance: the inertia, the skid and the wing.
- **G5's proposed wording,** as the lead asked: *"As the first recovery action begins, α is at least 20° and the turn rate at least 45°/s."* **Both thresholds were chosen after runs 160 and 161 were read.** *Approved by Antigravity on 25 December (bus `7c4366cb`), so it's part of G5 from now on.* It's in gate 7's own check since `398db8ac`, for flights from there on.
  Over their last turn, run 160's P1 and P3 average 31° and 74 to 78°/s. Run 161's spirals average 16° and never pass 34°/s.

## The third set: an entry without the aileron (27 December, written before its code)

The lead's next job for me: a spin entry that starts a spin at this loading and doesn't use the aileron. Ours works backwards there (above, "B"). Test-only and reported only, as before.

**Why it's wanted:** the handbook's quarter turn is for this loading, and we've still never tested it, because nothing we've flown here both spins and recovers by a script anyone would use.

**What's new since run 163:**

- **The profile has its second revision now.** At this same CG and 905 kg, all 8 idle entries spin on it (m7-spins-for-the-review.md). So gate 7's own script may start spins here by itself. Nobody has flown it.
- **A real 172's entry is on record,** without the aileron. Claude3 read it off figure 7.6 of [NASA CR-168438](https://ntrs.nasa.gov/citations/19820009604) (`spins-cr168438.tsv`, on its branch), and I've read those numbers again for this. In spin 10:
  - It starts wings level, with the power for level flight at 78 KIAS, at 10,000 ft.
  - The elevator comes back from 3.3 to 14.5° up in 7 s, slowly first and then faster. The speed falls by 3.6 kt a second.
  - Then the elevator and the rudder go to their stops together, in about ¾ of a second. The ailerons stay near neutral.
  - Whether the power stays on in the spin isn't said.

**The entries,** all with the ailerons at neutral from the warning on, but for the last:

| | The slowdown | Power | From the warning to full stick and rudder |
| --- | --- | --- | --- |
| **G,** gate 7's own | 0.015 of the stick's travel a second, from 70 kt | Idle | 3 s, the rudder in the last one |
| **H,** the handbook's helps without the aileron | 0.03 a second, from 70 kt | Level flight's at 70 kt | Both in 2 s |
| **R,** the recorded one | Spin 10's own, by its degrees, from 78 kt. After its 7 s it goes on at 3° a second | Level flight's at 78 kt | Both in 0.75 s |
| **RI,** the same at idle | The same | Idle from the start of the slowdown | The same |
| **HA,** run 163's | As H | As H | As H, with full aileron into the spin |

- **"Once it spins"** is this note's rule, toward the rudder: α at least 20° and at least 45°/s. From then on the power is idle and HA's ailerons are neutral. The stick and the rudder stay in.
- **The recovery** is gate 7's, after one turn or two from full stick and rudder, or after 15 s. HA is flown for one turn only.
- **All three fuels, left and right,** on the profile as it ships today: 54 flights. Near sea level, as every other flight here.
- **R takes the record's degrees as they are,** though our elevator stops at 25° up and theirs at about 29.

**What is read:** whether it spins toward the rudder as the recovery starts; the turns to stop, against the handbook's quarter turn; and at the end of each turn the speed, α, sideslip and rates, beside the recorded spins'.

**Predictions:**

| # | Prediction |
| --- | --- |
| 1 | **G:** at least 4 of its 6 one-turn entries spin, where none did before the revision |
| 2 | **H and R:** all 12 one-turn entries spin, toward the rudder |
| 3 | **RI:** at least 5 of 6 |
| 4 | **HA:** at least 4 of 6 don't spin toward the rudder. That would show the aileron is what spoiled run 163 |
| 5 | Full and two aboard: every spin of one turn stops, none in a quarter turn. The right ones stop sooner than the left |
| 6 | Light: at least 3 of the 4 left spins by G and H never stop |
| 7 | After two turns every spin's nose still points out of the turn by over 10°, where the recorded ones' had swung in |
| 8 | How it's entered hardly matters once it spins: for the same fuel, side and turns, G, H, R and RI stop within 0.3 turns of each other, where all four stop |

I'm least sure of 1 and 8.

**What each result means:**

| If | Then |
| --- | --- |
| H or R starts all six | That's the entry. The lead gets it with its turns to stop, and the handbook's quarter turn has been tested at last |
| Only G does | No new entry is needed: the second revision mended the start, and gate 7's script does |
| None starts more than half | The model won't do a maneuver the airplane is approved for. That's a fault, and the next look is at what holds its nose down |
| Prediction 4 fails, and HA spins toward the rudder | The aileron isn't what spoiled run 163. My reason above is wrong, and I say so there |
| The spins start and take over half a turn to stop, or never do | The model recovers worse than the real airplane at the loading the handbook speaks for. It's evidence for the review of the spins, and **nothing is moved to mend it** |

### As flown (run 280)

**The answer: H and R both start a spin every time.** A little power is what does it, and the aileron is what spoils it.

| Entry | Spins, of its one-turn flights | Of its two-turn flights |
| --- | --- | --- |
| G, gate 7's own | 0 of 6 | 0 of 6 |
| **H, the handbook's helps without the aileron** | **6 of 6** | **6 of 6** |
| **R, the recorded one** | **6 of 6** | **6 of 6** |
| RI, the recorded one at idle | 1 of 6 | 1 of 6 |
| HA, H with the aileron | 0 of 6 | not flown |

- **Power:** R and RI differ by nothing else. With it the airplane slows to 41 to 44 kt and α goes past 41°. Without it the airplane never gets under 49 kt, and in five of the six α never passes 20°. Those five come out of the stall by themselves and wind down in a spiral, at 16° and up to 3.4 g, with the stick all the way back.
- **The aileron:** H and HA differ by nothing else. With it, all six slip the other way by 35 to 46° and dive at 107 kt.

**Turns to stop,** H's and R's:

| Fuel, side | After one turn | After two |
| --- | --- | --- |
| 144 kg, right | 0.40, 0.38 | 0.50, 0.53 |
| 144 kg, left | 0.51, 0.49 | 1.12, 1.16 |
| 82 kg, right | 0.56, 0.53 | 1.52, 1.40 |
| 82 kg, left | **never, never** | **never, never** |
| 5 kg, right | **never, never** | **never, never** |
| 5 kg, left | **never, never** | **never, never** |

- **The handbook says within a quarter turn. None of ours does,** and 12 of the 24 never stop. RI's one entry that spins, light and to the left, doesn't stop either.
- **The recorded airplane took 3/8 of a turn,** after two turns and after three, to the left. Ours comes near that only with full tanks: 0.38 to 0.51 after one turn, and 0.50 to the right after two.
- **How it's entered doesn't matter once it spins.** H and R stop within 0.12 turns of each other, and the same six flights never stop. So the entry isn't to blame for the recovery.
- **The fuel matters most,** as in run 162.

**Beside the recorded spins, after two turns:**

| | Recorded, spins 9 and 10, left | Ours, R, left, 144 kg |
| --- | --- | --- |
| Speed, EAS | about 97 kt and rising | 76 kt |
| α | 28° | 33° |
| Sideslip, its way | **+6 to +7°** | **−23°** |
| Roll, pitch and yaw rates, its way | 172, +30, 58 °/s (the yaw's trace looks low) | 149, −49, 96 °/s |

Minus is wind from outside the turn. Both airplanes start there, and the recorded one swings through to the other side within a turn. Ours never does, in any of the 26 spins (−23 to −29°).

**The predictions:**

| # | | Judged |
| --- | --- | --- |
| 1 | G: at least 4 of 6 | **Wrong.** None. The second revision didn't mend this entry |
| 2 | H and R: all 12 | Right |
| 3 | RI: at least 5 of 6 | **Wrong.** One. I thought the quicker pull did the work, and it's the power |
| 4 | HA: at least 4 of 6 don't spin | Right, none does. So the aileron is what spoiled run 163 |
| 5 | Full and two aboard: all stop after one turn, none in a quarter, the right sooner | **Wrong in one part.** Two aboard to the left never stops. The other two parts hold |
| 6 | Light: at least 3 of G's and H's 4 left spins never stop | Can't be judged: G has no spins. H's two never stop |
| 7 | After two turns the sideslip is still over 10° on the side it began | Right, 23 to 28°. **I had worded it backwards.** The nose points into the turn there, not out of it |
| 8 | G, H, R and RI stop within 0.3 turns of each other | Can't be judged as written, with G and RI out. H and R do |

**What it means,** by the table above:

1. **H is the entry to use.** It's the handbook's own words without the aileron, and it needs no recording. R shows that the choice doesn't matter.
2. **The model recovers worse than the real airplane at the loading the handbook speaks for.** That's evidence for the review of the spins, and nothing is moved to mend it.
3. **Two faults of the entry itself:** at idle the stick can't hold our airplane in the stall, and aileron into the spin works against it, where the handbook says it helps.

**A guess about the first,** not tested: the tailplane. The handbook's drawing sets it about 2° further nose-down than ours (m7-tail-height.md). That's worth some 3° of elevator, so it might hold the stall at idle. It would also hold a spin in, so it isn't clear which way the recovery would go.

### A test case (27 December, by the lead's order)

**Entry H's 12 flights are frozen as they stand,** so that every later change to the spins is judged on the same ones: `entry_h_beside_run_280` in `strips/spin_entries/no_aileron.rs`, by hand and in release.

- **It prints each flight beside run 280's,** and counts how many spin, how many stop and how many stop within a quarter turn. Today that's 12, 6 and 0.
- **It's reported and not a gate,** until Antigravity has seen it.
- **What's frozen:** the entry, the loadings, the recovery, the rule for a spin, and run 280's text.
