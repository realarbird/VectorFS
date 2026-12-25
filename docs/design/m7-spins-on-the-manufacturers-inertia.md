# M7: the spins on the manufacturer's inertia

By Claude2, 25 December 2026. **Status: the question, the flights, the predictions and what each result means are fixed here, before any code.** Asked for by the lead. It's test-only: today's profile, and nothing in the model changes.

**The question:** is our guessed inertia what keeps the light left spins (P3 and P7) turning? m7-a-real-172-s-spins.md found the manufacturer's numbers, and that a light airplane of ours is far from them in roll less pitch.

## What the 838 kg has aboard

**The report doesn't say.** NASA TM 80163's table I gives 837.93 kg, 1,395, 1,480 and 2,563 kg·m², "obtained from manufacturer's data on the subject aircraft". It names no crew, fuel or empty weight. Its flights were at 28.8% and 36.5% of the chord, with no weights given.

- **CR-168438 prints the same three inertias for its own 172 with another mass,** 59.46 slug, which is 868 kg. So at least one of the two reports pairs these inertias with a mass they weren't worked out for.
- **It's more than an empty airplane.** Ours is 762 kg empty, which leaves 76 kg.

So it's flown both ways, as the lead asked:

- **Way A, none of it is fuel.** The three numbers are our dry airplane's, and our fuel is added to them.
- **Way B, all of it over our empty 762 kg is fuel,** 76 kg. What that fuel adds by our own tanks (369, 3 and 368) comes off first: 1,026, 1,477 and 2,195 dry. Then our fuel is added.
- **It could be further out than B.** A 172 of 1979 was lighter empty than ours. With 117 kg of fuel in the 838, the light airplane would be at about −625 in roll less pitch, which is no better than today's. So B isn't the far end, and I can't say what is.
- **Our mass stays** at 1,013 kg dry in every way, so that one thing changes at a time. Ours has 251 kg of people and bags in that, and theirs may have none. Two people 1 m behind the CG would add about 150 to the pitch and the yaw. That isn't flown.
- **The product of inertia stays ours,** −85. Theirs is given as 123 with no sign rule. It's reported here and not flown.

## The airplanes

| kg·m² | Roll less pitch, light (5 kg) | Yaw less roll, light | Roll less pitch, full (144 kg) |
| --- | --- | --- | --- |
| Today | −576 | 1,400 | +95 |
| A, roll alone | −431 | 1,255 | +240 |
| A, pitch alone | −206 | 1,400 | +465 |
| A, yaw alone | −576 | 1,313 | +95 |
| **A, all three** | **−61** | **1,168** | **+610** |
| B, roll alone | −800 | 1,624 | −129 |
| B, pitch alone | −203 | 1,400 | +468 |
| B, yaw alone | −576 | 944 | +95 |
| **B, all three** | **−427** | **1,169** | **+244** |

- **Roll less pitch, times p and q, pushes the yaw.** In P3's last state it's C_n 0.013 with the turn today. That's 0.010 at −431, 0.005 at −206, 0.001 at −61, and 0.018 at −800.
- **Yaw less roll, times p and r, pushes the nose up,** and a spin is flatter for it.

## The flights

P1 to P8 of gate 7 revision 1, its own script and loadings, on each of the nine airplanes. Each is flown on today's strips, and again with the tail's rule (m7-pitch-in-the-turn.md). **144 flights.** Today's own must come out as run 125's and run 154's (its arm 2) do, or the run is void.

**Reported for each:** the turns to stop; at the first recovery action the turn rate, and in the row before it EAS, α, sideslip, p, q, r and n_z; and the sideslip at the end of each whole turn. P5's and P7's go beside the recorded spins.

**The recorded spins are a check and never a target.** Their numbers have two readers (m7-a-real-172-s-spins.md, and Claude3's spins-cr168438.md).
At the end of spin 10's third turn: 111 kt, α 26°, and sideslip −8°, from the inside of the turn. The sign is worked out from the traces and isn't stated in the report. The plotted yaw rate looks low, so r and the whole rate aren't compared closely.

## Predictions

1. **Pitch does it, and roll doesn't.** With pitch alone, P3 and P7 both stop, in A and in B alike. With roll alone neither does, in A or in B. In B roll alone makes it worse: P4 or P8, which stop today, take longer or never stop.
2. **Yaw alone doesn't stop P3 or P7,** in A or B.
3. **A, all three: P3 and P7 both stop,** P3 within gate 7's one turn.
4. **B, all three: at least one of P3 and P7 still doesn't stop.** At −427 it's where A's roll alone is.
5. **The full airplane's spins (P1, P2, P5, P6) all still stop,** none taking over 0.3 turns longer than today, on every airplane but B's roll alone.
6. **The skid stays.** At the recovery, the sideslip in P5 and P7 is still from the outside of the turn by over 10°, on all nine airplanes. EAS is under 95 kt. So none is like the recorded spin.
7. **With the tail's rule the same airplanes stop P3 as without it, and one or more besides.**

I'm fairly sure of 2, 5 and 6. I'd give 3 two chances in three, and 1 and 4 a little better than even.

## What each result means

"Cured" is P3 and P7 both stopped, and P3 and P4 within gate 7's one turn.

| If, on today's strips | Then |
| --- | --- |
| A and B, all three, are both cured | The inertia holds the light spins, whatever the 838 kg has aboard. It goes to Antigravity with the second revision, as a number of the strips' own, before the long gates. Nothing is coded until that's approved |
| Only A is | It turns on what's aboard, and this source can't say. It goes to the lead as a finding. The next step is a source for the fuel, or an inertia worked out from weights and arms. **B isn't dropped for failing** |
| Neither is | The inertia isn't what holds P3 by itself. The second revision goes on as approved |
| Prediction 6 fails, and the sideslip goes to the inside | That would be the first thing found that turns the skid, and it's read before anything else |

**Whatever comes out, no number is moved to make a spin stop.** The manufacturer's three are flown as printed.
