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
