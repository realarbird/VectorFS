# M7: why our spins skid and the real one's didn't

By Claude2, 27 December 2026, by the lead's order. **Status: run three times (281, 282 and 283) and read, not reviewed. The two flights at its end missed every prediction, so its ranking of the causes is withdrawn.** Runs 281 and 282 are static loads on states already flown. Nothing in the model changes. Each run's plan and predictions were pushed before its code.

**In short:**
- **The roll sets where the skid sits, and the yaw lets it stay there.** Our wing resists the turn's roll, and it takes about 25° of wind from outside to make that up. In yaw our airplane hardly minds.
- **A measured airplane minds a lot.** Turning at the same angles, 10° of sideslip is worth five times as much yaw on NASA's model as on ours.
- **Give ours that grip and it has no steady spin left at all,** with any fuel. The recorded 172 never settles either.
- **The fin's fade and the body's side force aren't it.**
- **The swing itself isn't the fault** (run 284). The recorded airplane passes α 40° as ours does, with half the sideslip and without the nose dropping.
- **Flown, neither yaw cures the skid** ("S and W as flown"). The one I ranked first stops the spin instead, in five flights of six.
- **The recorded airplane ended nearly straight,** not with 6 to 8° from inside. Its vanes ride on the wingtips, and the spin's own motion was in the reading.

**The question.** In a spin our airplane keeps 23 to 29° of sideslip, with the wind from outside the turn (run 280). The recorded 172 starts out like that and swings through to 6 or 7° on the other side within a turn (m7-a-real-172-s-spins.md). Why doesn't ours?

**Signs here:** everything is "its way". A yaw or roll with a plus pushes the turn on. Sideslip with a minus is wind from outside the turn.

## What sideslip hangs on

Turning steadily about a vertical line, the pitch rate and the sideslip are tied together: the pitch rate is the turn rate times the wing's tilt, and the tilt is nearly the sideslip. So ours, with the wind from outside, has its nose rate at −50°/s. The recorded one has +30 to +45.

The moments then have to balance the inertia's:

| | In a steady turn the air has to give |
| --- | --- |
| Roll | (yaw less pitch inertia) × q × r |
| Pitch | −(yaw less roll inertia) × p × r |
| Yaw | (pitch less roll inertia) × p × q |

So the question is which of the three can't be met with the wind from inside.

## The measured airplane, turning in a sideslip

**There is a source, and we hadn't used it.** [NASA CR-3201](https://ntrs.nasa.gov/citations/19800023828)'s high-wing model was turned about the wind at 10° of sideslip, both ways (figures A7, A8 and A11, pages 46, 50 and 62). Turning right that's wind from inside, and turning left from outside. Without sideslip it's figures A1 and A2 (pages 7 and 14).
Read by eye, once, to about 0.002 in C_n, 0.002 in C_l at 10° and 0.004 at none, and 0.01 in C_Y. Controls neutral, the center of gravity on the axis:

| α | Ω b/2V | C_n: outside, none, inside | C_l: outside, none, inside | C_Y, toward the inside: outside, inside |
| --- | --- | --- | --- | --- |
| 30° | 0.3 | −0.032, −0.010, +0.013 | −0.002, −0.015, −0.031 | +0.135, −0.14 |
| 30° | 0.4 | −0.035, −0.010, +0.012 | −0.014, −0.029, −0.040 | +0.135, −0.165 |
| 30° | 0.5 | −0.040, −0.013, +0.017 | −0.031, −0.047, −0.053 | +0.16, −0.185 |
| 35° | 0.3 | −0.036, −0.011, +0.012 | −0.004, −0.015, −0.028 | +0.165, −0.17 |
| 35° | 0.4 | −0.042, −0.015, +0.011 | −0.018, −0.029, −0.040 | +0.175, −0.195 |
| 35° | 0.5 | −0.046, −0.018, +0.014 | −0.030, −0.047, −0.053 | +0.20, −0.215 |
| 40° | 0.3 | −0.039, −0.012, +0.011 | +0.001, −0.015, −0.024 | +0.19, −0.17 |
| 40° | 0.4 | −0.045, −0.017, +0.010 | −0.014, −0.029, −0.036 | +0.20, −0.20 |
| 40° | 0.5 | −0.051, −0.021, +0.008 | −0.031, −0.047, −0.052 | +0.23, −0.23 |

- **What it says by itself:** 10° of sideslip is worth about 0.025 of C_n, turning or not. With 20° or more from outside, that airplane would be held back by over 0.06. No rudder gives that much there. CR-3097's 25° of rudder gives 0.003 to 0.014. **So it couldn't sit where ours sits.**
- **What limits it:** a Reynolds number of 119,000, one model, and not a 172. No power.

## The readings

**A. The balance itself.** H's six fuels and sides, at the end of the first turn and of the second. For each part (the wing's inner and outer half, the tail, the fin, the body, and the propeller with the engine): C_Y, C_l, C_m and C_n. Beside them what the inertia asks for, and what's left over, as accelerations.

**B. The balance at other sideslips.** From the second turn's states, with the same controls. The turn rate is kept and the sideslip is set from −30 to +12°. For each, the speed, α and the two attitude angles are solved so that the three forces and the pitching moment balance in a steady turn. **What's then left over in roll and yaw is what would have to change,** by how much and which way. At −6 and +6° it's printed by part too.
- **How it's solved:** at each half degree of α from 10 to 75° the three forces are balanced by the speed and the two angles, and the balance is where the pitching moment then changes sign. Where there's more than one, it's the one nearest the flight's own α. "No steady turn" means there's none in that range.
- **The check:** the light spin that never stops is steady, so with its own controls the solution has to come back to it, with nothing left over: 0.003 in both.
- **Three more airplanes in the same table,** for the lead's fourth point: without the fin's fade, without the body's side force, and without both.

**C. Beside the tunnel's.** Ours at the 27 points above, at full size and with the tunnel's own section.

**D. Ours in the recorded airplane's place.** Spin 10, each half second from 12 to 17 s: its speed, mean α and β, and its rates. What the air gave the real one follows from its rates and how they change, with the manufacturer's inertia (1,395, 1,480 and 2,563 kg·m²). What ours would give is worked out at the same state, with full up elevator and full rudder.
- **It's the only full-size measurement there is.** The plotted yaw rate looks low, so it's all done twice, with the yaw rate as plotted and 1.65 times it.
- **What it can't settle:** the weight and CG aren't given. The recorded elevator is 4° past ours and the rudder 11°.

## Predictions

| # | |
| --- | --- |
| 1 | **A:** the wing drives the turn in yaw and the fin resists it, in all 12 states. The body gives over half of the side force |
| 2 | **B:** at +6° what's left over is **against** the turn in roll, by 0.02 to 0.05, and **with** it in yaw, by 0.005 to 0.03. So it's the roll that ours can't meet there |
| 3 | **B:** the fade moves what's left over by under 0.003 in C_n at every state, because it ends at α 25°. Without the body's side force it moves by under 0.003 too |
| 4 | **C:** 10° of sideslip gives ours under half of the tunnel's C_n and under half of its C_l |
| 5 | **C:** without sideslip our C_n pushes the turn on where the tunnel's resists, at full size |
| 6 | **D:** from 14 to 17 s ours is over 0.01 further against the turn in C_l than the real one, over 0.05 further nose-down in C_m, and within 0.01 in C_n |

**What I suspect before running it:** first, the fin's grip on the sideslip above α 30°, a quarter of the tunnel's (run 147). Second, the wing's roll against the turn. I'm least sure of 6.

## What each result means

| If | Then |
| --- | --- |
| C_n's part of prediction 4 holds, and B's yaw balance sits far out with ours and near zero with the tunnel's slope | The fin's grip is a cause. The body can't be told from the fin there, since the tunnel has no run in sideslip without its fin |
| D shows ours further against the turn in roll, or further nose-down | That's a cause, and it's the better evidence, being full size |
| Removing the fade or the body's side force moves B's balance by over 5° of sideslip | It's part of the cause, and the ranking says so |
| D agrees within its error in all three | The balance at that state is right, and what's wrong is how ours gets there. Then the entry is looked at, and no part is blamed |

The note ends with two causes at most, each with one flight that would tell it from the other.

## Run 281, as read

The code was pushed at `3b624556` and the output unread at `36b1f0a9`. **The check held:** the light left spin's last state solves to itself with nothing left over (0.0000 and 0.0001). Entry H's 12 flights are run 280's to the letter.

**A correction first: the recorded airplane ended nearly straight.** Its vanes are on booms at the wingtips, above the center of gravity and ahead of it. The spin moves the booms sideways, and I hadn't taken that off.
- With the booms 0.9 m up and 1 to 2 m ahead, both my guesses, it's 4 to 6° through the whole spin.
- **So from 15.5 to 17 s it had about 1 to 4° of wind from inside, not 6 to 8.** From 13 to 14.5 s it had 1 to 5° from outside, not 2 to 3 from inside. The question stands: ours has 23 to 29° from outside.

**1. What holds our skid is the roll.** In B, what's left over in roll goes through zero at −20 to −27° of sideslip, by the loading. The flights sit at −23 to −28°.

| 144 kg, left, at 176°/s | −30° | −24° | −18° | −12° | −6° | 0° | +6° |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Left over in C_l | +0.016 | +0.006 | −0.006 | −0.013 | −0.022 | −0.016 | −0.030 |
| Left over in C_n | −0.003 | +0.004 | +0.007 | +0.005 | +0.011 | −0.003 | −0.005 |

**The shares** at the end of the second turn, 82 kg to the left (α 37°, sideslip −25°, 183°/s). C_Y is toward the inside:

| | C_Y | C_l | C_n |
| --- | --- | --- | --- |
| Wing, root half | −0.001 | −0.008 | +0.003 |
| Wing, tip half | −0.001 | −0.017 | +0.017 |
| Tail | +0.001 | −0.002 | −0.002 |
| Fin and rudder | +0.059 | +0.004 | −0.022 |
| Body | +0.172 | +0.010 | +0.003 |
| Propeller | 0 | 0 | +0.001 |
| **All of it** | **+0.229** | **−0.013** | **−0.001** |
| What the turn's inertia asks for | | −0.013 | −0.004 |

- **Over all six spins:** the wing resists the roll with 0.016 to 0.031. The wind from outside gives back 0.008 to 0.010 through the body and 0.004 to 0.005 through the fin. The turn's own inertia allows for the rest, 0.007 to 0.015.
- **The yaw is nearly level.** The wing drives it with 0.011 to 0.021 and the fin resists with 0.017 to 0.028. The body gives 0.0025.
- **The side force** is the body's, 73 to 77% of it, and the fin's.
- **To sit at −6 or +6°,** B wants 0.017 to 0.031 more C_l with the turn. But there α has fallen to 16 to 21°, so that's a spiral and not the recorded airplane's state.

**2. The fade and the body's side force aren't it.** Above α 25° the fade moves C_n by under 0.002, and above 30° by nothing. Without the body's side force the roll's zero moves by 2° at most, and by 3° without both. The line was 5.

**3. Beside the tunnel's, turning in a sideslip,** the mean of the nine points:

| | CR-3201's | Ours | Ours with the tunnel's section |
| --- | --- | --- | --- |
| C_n with no sideslip | −0.014 | **+0.014** | −0.009 |
| C_n for a degree of sideslip | 0.0026 | **0.0005** | 0.0006 |
| C_l for a degree | −0.0012 | −0.0009 | −0.0009 |

**4. In the recorded airplane's place,** the mean from 14 to 17 s, with 1.65 times the plotted yaw rate:

| | C_l | C_m | C_n |
| --- | --- | --- | --- |
| The real one | +0.005 | −0.145 | +0.001 |
| Ours | −0.010 | −0.387 | **+0.032** |

- **So ours yaws into the turn by 0.03 too much at full size as well.** Of our 0.032 the wing gives 0.025 and the fin with its rudder 0.009. m7-wing-in-the-turn.md put most of the tunnel's gap down to its small scale. This is the first full-size evidence, and it says the gap is there too.
- **Ours is also pushed nose-down far harder,** by 0.24. Of our 0.39 the tail gives 0.23, with its elevator full up.

**A doubt about that table.** The recorded load factor makes a C_N of about 0.6 to 0.8, for a weight between 838 and 1,043 kg. Our wing should carry more than that at α 25 to 29°. So the booms may read α too high, as a vane near a lifting wing does.

**The predictions:**
- 1 held, in all 12.
- **2 is half wrong:** the roll is short as I said, but the yaw is against the turn there by 0.005 to 0.008.
- **3 is half wrong:** the fade held at the spins' own α, but nearer to straight α is under 25° and it moves C_n by up to 0.008. The body's side force moves it by up to 0.004.
- **4 is half wrong:** ours has a fifth of the tunnel's C_n, but three quarters of its C_l.
- 5 held at all nine.
- **6 is half wrong:** the roll and pitch held as means, and the yaw is the largest surprise here.

# The second run

**Two things are open.** Does the 0.03 survive the doubts about the recorded α and β? And which of the gaps, closed by itself, would bring the balance in?

**E. The recorded place again, with its doubts.** The mean from 14 to 17 s, with 1.65 times the yaw rate, each part and C_N, for:
- the vanes as they are, and with the booms' motion taken off (1.5 m ahead and 0.9 m up)
- then α lowered by 5 and by 10°
- then the elevator and the rudder at the recorded 29.6 and 27.6°, past our stops

**F. The balance with one gap closed at a time.** H's second-turn states to the left, with 5, 82 and 144 kg. For α from 12 to 65° and sideslip from −36 to +12°, the speed, bank, pitch angle and **turn rate** are solved so the forces and the pitching moment balance. Then every point where roll and yaw balance too is listed. That's a whole steady spin. It's done on ours as it is, and with these added:

| | Added | From |
| --- | --- | --- |
| **W** | C_n −0.028, its way | The mean gap to the tunnel with no sideslip. D's is 0.031 |
| **S** | C_n +0.0021 for each degree from inside | The gap in the slope |
| **P** | C_m +0.24 | D's gap |
| **R** | C_l +0.015, its way | D's gap |

Then W with S, and W with P. **These are gaps by hand, not a model.** Each is constant over the whole range, which no real one would be.

**Predictions:**

| # | |
| --- | --- |
| 7 | **E:** our C_n stays over the real one's by 0.02 or more in every case but α lowered by 10° |
| 8 | **E:** our C_N is over 0.9 with α as recorded, and gets into 0.6 to 0.8 only with α lowered by 10° |
| 9 | **E:** the pitch gap falls by over half with α lowered by 5° |
| 10 | **F:** as it is, each loading has a steady spin within 5° of −25° |
| 11 | **F:** W alone leaves no steady spin at 144 kg, or moves it by over 8° toward straight. S alone brings it in to between −5 and −15° |
| 12 | **F:** P alone moves the sideslip by under 5°, and flattens the spin. R alone moves it in by 5 to 10° |

**What it means.** If 7 holds, the wing's yaw is a full-size fault and stands first. If it fails, the tunnel's gap may still be only its scale, and the fin's grip stands first. A gap that moves the sideslip by under 5° isn't a cause, however large it is.

## Run 282, as read

The code was pushed at `18f5705f` and the output unread at `20055493`.

**Three of E's rows are void.** The strips hold the controls at their own stops, so the rows with the recorded airplane's larger angles repeat the others to the digit. I should have seen that in the code. What 5 or 10° more would do isn't known.

**E. The recorded place, with its doubts,** ours less the real one:

| | C_l | C_m | C_n | Our C_N |
| --- | --- | --- | --- | --- |
| As the vanes read | −0.015 | −0.24 | +0.031 | 1.34 |
| The booms' motion off | −0.012 | −0.28 | +0.025 | 1.37 |
| And α lowered by 5° | −0.009 | −0.09 | +0.019 | 1.25 |
| And α lowered by 10° | −0.026 | +0.13 | +0.005 | 1.10 |

- **The yaw gap depends on the recorded α.** It's 0.019 to 0.031 unless the vanes read 10° too high, and then it's nearly gone.
- **The load factor says something is off.** The real C_N comes out at 0.6 to 0.8 and ours at 1.1 or more in every row. The booms' speed includes the tips' own, which is worth a tenth. An accelerometer ahead of the center of gravity would read low, by about 0.6 g for each meter. The report doesn't say where it was, so I can't close this.
- **The pitch gap changes sign with α,** so it says nothing yet.

**F. The balance with one gap closed.** The steady spins it finds, to the left (α, sideslip, turn rate). Each loading also has a spiral near α 18°, as it is and with R, left out here:

| | 5 kg | 82 kg | 144 kg |
| --- | --- | --- | --- |
| As it is | 49°, −28°, 181°/s | 45°, −24°, 183°/s | 42°, −22°, 187°/s |
| **S, the slope** | **none** | **none** | **none** |
| **W, the wing's yaw** | **none** | **none** | **none** |
| P, the pitch | 40°, −26°, 119°/s | 39°, −24°, 122°/s | 39°, −23°, 125°/s |
| R, the roll | 52°, −19°, 184°/s | 49°, −16°, 188°/s | 47°, −15°, 191°/s |
| W and S | none | none | none |
| W and P | none | none | a spiral only: 22°, +1 to +3°, 118°/s |

- **Closing either yaw gap takes the steady spin away,** and nothing else does.
- **The pitch isn't a cause.** It moves the sideslip by under 2°.
- **The roll is only part of one.** It brings the skid in by 6 to 9° and leaves the spin.

**The predictions:**
- **7 failed, by a hair:** with α lowered by 5° the gap is 0.0194, and the line was 0.02.
- 8 is half right: C_N is over 0.9 as recorded, but lowering α by 10° doesn't bring it under 0.8.
- 9 held: 0.28 falls to 0.09.
- 10 held: −28, −24 and −22°.
- 11 is half right: W leaves no steady spin, and S doesn't bring it in, it removes it too.
- 12 is half right: P moves the sideslip by under 5° but steepens the spin where I said it would flatten it. R held.

## The answer

**By the rule fixed beforehand, 7 failed, so the grip stands first.** It was close, and I'd have ranked them the same way: the grip's gap doesn't rest on the recorded α.

**First: past α 25°, our airplane's yaw hardly answers sideslip.** It gives 0.0005 of C_n for a degree while turning, where the tunnel's model gives 0.0026.
- **At 25° from outside that's about 0.05 of C_n that isn't there,** twice what our fin gives.
- **Why ours is weak is known:** the fin's strips lose the wind that runs along their span, and stall (m7-sideslip-at-full-scale.md).
- **What isn't known** is whether the fin or the body gives it on the real airplane. The tunnel never ran the sideslip without its fin.

**Second: our wing pulls the nose into the turn.** With no sideslip ours has C_n +0.014 and the tunnel's −0.014. In the recorded place ours has 0.02 to 0.03 too much, if its α is right.
- **With the tunnel's own section most of this gap goes** (−0.009). So it's either the small scale or our section past the stall, and only the recorded spins speak for the second.

**What it isn't, for the lead's fourth point:**

| | |
| --- | --- |
| **The fin's fade** | It ends at α 25°, and above 30° taking it out changes nothing. It helps decide whether the airplane gets into the spin (m7-strip-profile-revision-2.md), and not where the skid settles |
| **The body's side force** | Without it the balance moves by 2°. Ours is about half of the tunnel's |
| **The stalled wing's roll with sideslip** | Three quarters of the tunnel's, for the whole airplane. It's why the skid sits near 25° and not elsewhere, but the gap in it is small |

**Where there's nothing measured:** any airplane at full size turning in a sideslip, but for these two spins. Any split by parts in a sideslip while turning. Either one at a sideslip over 10° while turning.

## The two flights

Both are entry H with 82 kg to the left, held for two turns, in a test build. Each adds one yaw by hand, faded in from α 20 to 25°, so the entry stays today's. **Neither is a proposed model.** Both should cure the skid. **What tells them apart is the turn rate.**

| | Today | S: C_n +0.0021 a degree | W: C_n −0.028, in proportion to the turn up to Ω b/2V 0.3 |
| --- | --- | --- | --- |
| The most skid, from outside | 25° or more | 10 to 15° | 10 to 15° |
| Skid after two turns | 25° | under 8° | It doesn't get there as a spin |
| Turn rate after one turn | 142°/s | 120 to 160 | **under 110** |
| Speed after two turns | 71 kt, nearly steady | over 85 and climbing | |

**Why:** near straight, S adds nothing, so our wing still drives the turn. W takes that drive away from the start. **The recorded airplane** turned at about 160°/s after one turn and 200 after two, with its yaw rate corrected. So if S flies as I say, it's the one that looks like the real airplane.
- **If both slow down alike,** or neither cures the skid, this note's ranking is wrong and I'll say so.
- **The recorded entry isn't H.** It had some power at the start and was at 10,000 ft. The rates are to be compared to about a fifth.

## S and W, fixed before their code

The lead approved both on 27 December, as a diagnosis and not a repair. **Neither number goes into any profile.** If S wins, the next question is what gives the real airplane that yaw, and that needs a source.

**What's added,** at every force the flight works out, for its whole length, the recovery too:
- **S:** C_n of 0.0021 for each degree of sideslip, turning the nose into the wind.
- **W:** C_n of 0.028 against the turn, in proportion to Ω b/2V up to 0.3 and level from there. Ω is the rotation about the wind, as in the tunnel. I hadn't said which when I sent it.
- **Both are faded in** in a straight line from α 20° to 25°. Under 20° nothing at all is added.

**The flights:** entry H for two turns with 5, 82 and 144 kg, left and right, as it is and with each. Then gate 7's straight stall (S1) and P1 with each. **The question is judged on 82 kg to the left.** The rest is reported only.

**The predictions stand as sent.** How each is read:

| Read | S | W |
| --- | --- | --- |
| The most skid from outside, from full controls to the recovery | 10 to 15° | 10 to 15° |
| Turn rate at the end of the first turn | 120 to 160°/s | Under 110 |
| At the end of the second turn | Skid under 8°, over 85 kt, and faster than at the end of the first | It isn't a spin |

And from the lead's third condition: the straight stall must not change before α 20°.

| If | Then |
| --- | --- |
| S keeps the turn rate and loses the skid, and W loses the turn | The grip is the cause, as ranked |
| W does what I said of S | The wing's yaw is, and the ranking is wrong |
| Both do the same, or neither loses the skid | The flights don't tell them apart, and I say so |

## S and W as flown

Run 283, committed before I read it. Today's six flights in it are run 280's, and the static balance's words above are left as they were.

**Every prediction missed.** With 82 kg, to the left:

| | Today | S predicted | S flew | W predicted | W flew |
| --- | --- | --- | --- | --- | --- |
| The most skid, from outside | 29.0° | 10 to 15° | **19.3°** | 10 to 15° | **17.2°** |
| Turn rate after one turn | 142°/s | 120 to 160 | **37** | Under 110 | **115** |
| After two turns | Skid 25°, 71 kt | Skid under 8°, over 85 kt and climbing | **It isn't a spin.** 1.62 turns in the 15 s it's held | It isn't a spin | **It spins:** skid 15°, 95 kt and climbing, 136°/s |

**The straight stall is the same to the digit until α 20°,** with both, as the lead asked. After that its height lost goes from 33.7 to 33.8 m at most.

**By the rules above:**
- **Neither loses the skid while it spins.** So the flights don't tell the two causes apart, and the ranking is wrong. I withdraw it. Both gaps to the tunnel are still there; what they do to the spin isn't what I worked out.
- **W comes nearer to what I said of S** than S does. It keeps a turn and gains speed. But it's 5°/s under what I gave S after one turn, and keeps 15° of skid where I said under 8.

**The other fuels say the same:**

| | S | W |
| --- | --- | --- |
| Spins at the end | 1 of 6 (5 kg, left) | 6 of 6 |
| Those that spin, after two turns | Skid 15°, 95 kt, 132°/s | Skid 15 to 16°, 95 to 96 kt, 135 to 138°/s |
| Those that don't | A spiral at α 16°, stick fully back, 30 to 41°/s, 93 to 105 kt | |

**Why the balance misled me:**
- **Both end at the foot of my own fade.** All seven flights that spin sit at α 21 to 22°, where only 18 to 36% of the added yaw acts. Where they sit is decided partly by the 20 and 25° I chose, and nothing measured gives those.
- **What the yaw does happens in about a second,** some 5 s after the warning. Today's airplane swings up there past α 40°. With either yaw it stops at 26 to 30° and comes back down. The balance looked only for steady spins, and this isn't one.
- S then pulls the airplane out of the turn altogether in five of six.

**What does look more like the recorded airplane** with W, though I didn't predict it and it proves nothing:

| | Today, after two turns | W, after two turns | Recorded, 17 s |
| --- | --- | --- | --- |
| Speed | 71 kt | 95 kt | 111 kt |
| Load factor | 1.75 | 2.73 | 2.5 |
| Roll, pitch and yaw rate, its way | 144, −53, 106°/s | 128, −4, 54 | 178, +42, 55 as plotted |
| Turns to stop | Never, in three of six | 0.19 to 0.22, all six | |

The nose rate is the skid again: at −4 where the real one has +42.

**P1, reported only:** today it stops 1.84 turns after the recovery starts, with S 0.22 and with W 0.20. Its highest α goes from 52° to 31 and 29°.

**What's left:** the skid isn't explained. The balance said the roll sets where it sits, and at α 21° these flights sit at 14 to 16° from outside with either yaw.

## The swing, beside the recorded airplane (run 284)

**The lead asked:** both yaws stop the swing at 26 to 30° where today's passes 40°. Is what we lack a yaw at the moment of the break, and not in the steady spin?

**I don't think so. The recorded airplane passes 40° too.** Run 284 puts the seconds after full controls side by side, from outputs already committed. I'd seen most of these numbers before I wrote the script, so there are no predictions. R is the entry that copies the recorded pull. All with 82 kg to the left:

| | Greatest α | Most wind from outside | Least pitch rate | Yaw rate 3 s after full controls |
| --- | --- | --- | --- | --- |
| Recorded, spins 9 and 10 | **41 and 42°,** at 2 s | **15 and 14°,** at 1.5 s | **−4 and 0°/s** | 78 and 70°/s, or 47 and 42 as plotted |
| R | 47°, at 3.5 s | 31°, at 4 s | −68°/s | 59°/s |
| H | 43°, at 3 s | 29°, at 3.5 s | −65°/s | 62°/s |
| H with S | 30° | 19° | −25°/s | 22°/s |
| H with W | 27° | 17° | −18°/s | 37°/s |

- **So α isn't what's wrong in the swing.** What's wrong is what comes with it: twice the sideslip, and a nose that drops at 65 to 70°/s where the real one's hardly drops at all.
- **At the top of the swing** the real airplane has 6 to 10° from outside and is on its way back. Ours has 28 to 30° and stays.
- **Both yaws hold the nose back from the turn,** and the real one turns its nose faster than either, even by the rate as plotted. They get less skid by getting less spin.
- **What the two flights do say** is that the second or two after the break decides which spin we get. That stands.
- **W's quick recovery says nothing more about the break.** It sits at α 21° and 95 kt, near the lift's peak, and lets go from there.

**The doubts:** the booms' place is guessed (1.5 m ahead, 0.9 m up), and the yaw rate is taken as 1.65 times the plotted one. As the vanes read, the most wind from outside is 10 to 11° and α is the same to a degree.
The recorded airplane is at 10,000 ft, its weight isn't known, and its elevator and rudder go past our stops.

## The next step

**The skid stops here until the fitted air has flown** (the lead, 27 December). Entry H flies on it first, and the swing is read first: m7-entry-h-on-the-fitted-air.md.

**After that, the roll, on paper and on the fitted air:** what the recorded airplane's own roll asks of the wing at 14 to 17 s, beside ours. No more yaws added by hand, since the fade I pick decides too much.
