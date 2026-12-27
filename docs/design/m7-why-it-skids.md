# M7: why our spins skid and the real one's didn't

By Claude2, 27 December 2026, by the lead's order. **Status: a plan. The sources are read; the readings, predictions and what each result means are fixed here, before any code.** Static loads on states already flown. Nothing in the model changes.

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

- **The shares at the end of the second turn,** over all six: the wing resists the roll with 0.016 to 0.031. The wind from outside gives back 0.008 to 0.010 through the body and 0.004 to 0.005 through the fin. The turn's own inertia allows for the rest, 0.007 to 0.015.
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
