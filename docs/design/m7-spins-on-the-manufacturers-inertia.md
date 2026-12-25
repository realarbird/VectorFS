# M7: the spins on the manufacturer's inertia

By Claude2, 25 December 2026. **Status: flown (run 170). On all three of the manufacturer's numbers every light spin stops, but how soon turns on how much of the 838 kg is fuel, which the source doesn't say. It went to the lead. Since then a 172's own weights and arms have been added up, and they don't give the manufacturer's pitch (m7-inertia-from-weights-and-arms.md): by the rule fixed there, these flights were on a wrong airplane, and today's inertia stands.** The question, the flights, the predictions and what each result means were fixed before any code. It's test-only: today's profile, and nothing in the model changes.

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

## As run

Run once at `e21c2d3d`, its output committed unread (`m7-strip-runs/170-spins-on-the-manufacturers-inertia.txt`). Today's own sixteen flights repeat run 125's and run 154's, so the run counts.

**Turns to stop, on today's strips:**

| | P1 | P2 | **P3** | P4 | P5 | P6 | **P7** | P8 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Today | 0.59 | 0.46 | **never** | 1.44 | 1.06 | 0.75 | **never** | 2.67 |
| A, roll alone | 0.49 | 0.35 | 1.49 | 0.86 | 0.78 | 0.57 | 2.65 | 1.23 |
| A, pitch alone | 0.40 | 0.20 | 0.82 | 0.57 | 0.66 | 0.53 | 1.47 | 0.90 |
| A, yaw alone | 0.57 | 0.45 | **never** | 1.34 | 0.99 | 0.68 | **never** | 1.91 |
| **A, all three** | 0.24 | 0.18 | **0.57** | 0.41 | 0.52 | 0.27 | **0.85** | 0.56 |
| B, roll alone | 0.87 | 0.63 | **never** | **never** | 1.78 | 1.27 | **never** | **never** |
| B, pitch alone | 0.40 | 0.20 | 0.82 | 0.56 | 0.65 | 0.53 | 1.46 | 0.90 |
| B, yaw alone | 0.48 | 0.37 | 1.74 | 0.98 | 0.67 | 0.51 | 1.48 | 0.93 |
| **B, all three** | 0.45 | 0.33 | **1.34** | 0.74 | 0.64 | 0.49 | **1.84** | 0.99 |

With the tail's rule as well, today's P3 stops in 3.32 and P7 never does. A's three give P3 0.56 and P7 0.81. B's give 1.17 and 1.51.

**At the first recovery action they're all spins:** none of the eight on A's or B's three is under α 21° or 106°/s. For the light left ones:

| | P3: turn rate, EAS, α, sideslip | P7: turn rate, EAS, α, sideslip |
| --- | --- | --- |
| Today | −150°/s, 66 kt, 37°, +29° | −175°/s, 72 kt, 44°, +32° |
| A, all three | −142°/s, 67 kt, 31°, +26° | −191°/s, 77 kt, 37°, +28° |
| B, all three | −151°/s, 67 kt, 37°, +30° | −188°/s, 74 kt, 42°, +32° |

**Beside the recorded spin, after three turns to the left:**

| | The real 172 | P5, today | P5 on A's three | P5 on B's three |
| --- | --- | --- | --- | --- |
| EAS | 111 kt, rising | 79 kt | 92 kt | 82 kt |
| α | 26° | 37° | 32° | 34° |
| **Sideslip** | **−8°** | **+24°** | **+22°** | **+24°** |
| p, q, °/s | −178, +42 | −152, −54 | −170, −48 | −157, −55 |
| n_z | 2.5 | 1.9 | 2.5 | 2.0 |

| Prediction | Result |
| --- | --- |
| 1. Pitch alone stops P3 and P7, and roll alone doesn't; B's roll alone makes it worse | **Half wrong.** Pitch does it both ways, and B's roll is worse. But A's roll alone stops both too, slowly |
| 2. Yaw alone doesn't | **Wrong in B:** 1.74 and 1.48. I'd said I was fairly sure |
| 3. A's three stop both, P3 within a turn | Held |
| 4. B's three leave at least one that never stops | **Wrong:** both stop, in 1.34 and 1.84 |
| 5. The full airplane's still stop, none over 0.3 turns later but on B's roll alone | Held. All of them stop sooner |
| 6. The skid stays over 10° outward, and EAS under 95 kt, in P5 and P7 | Held. On A's three P6, to the right, reaches 100 kt with its skid down to 14° |
| 7. The tail's rule adds one or more | Held: today's P3, and P3 and P7 on A's yaw |

- **By the table fixed above, only A is cured.** In B both stop, but P3 takes 1.34 turns where gate 7 allows one.
- **So the inertia is a large part of what holds the light spins,** whatever is aboard. Every way with all three numbers stops every spin, and today's doesn't.
- **I missed the yaw inertia.** A lighter airplane in yaw is easier for the rudder to stop, and I'd only looked at what drives the turn.
- **It doesn't touch the skid.** The nose still sits 22 to 32° out where the real one has come back through. So the inertia isn't why ours don't look like the recorded spin. That's left for the second revision's body side force.
- **What would settle it:** how much of the 838 kg is fuel. Or an inertia worked out from a 172's own weights and arms. Neither is started.
- **Nothing is proposed here as a number.** That's the lead's, and then Antigravity's.

## A second published set, and it's most likely a Cessna 182's

Found after the flights, 25 December. **An earlier version of this section (`738ce659`) took it for a 172's and said it weakened the case for a change. That was wrong.**

| kg·m² | Mass | Roll | Pitch | Yaw | Roll less pitch |
| --- | --- | --- | --- | --- | --- |
| The second set | 1,043 or 1,202 kg | 1,285 | 1,825 | 2,667 | −540 |
| Ours with 5 kg of fuel | 1,018 kg | 1,274 | 1,850 | 2,674 | −576 |
| The manufacturer's (TM 80163) | 838 kg | 1,395 | 1,480 | 2,563 | −85 |

- **As a 172's:** the [data page of the University of Illinois's Cessna 172 model](https://de3mirror.flightgear.org/fgdata/fgdata_2020_3/Aircraft-uiuc/models/cessna172/linear.html) (2000), kept with FlightGear, has 948, 1,346 and 1,967 slug·ft² at 2,300 lb. It names only its own code as the source.
- **As a 182's:** a [later paper from the same group](https://m-selig.web.engr.illinois.edu/pubs/AnandaVahoraDantskerSelig-2017-AIAA-Paper-2017-4077-DesMethodforDynScalingGA.pdf) (Ananda and others, AIAA 2017-4077, table 4) gives the same three for the Cessna 182 A, B and C, at 2,650 lb at most. It takes them from Roskam's *Airplane Flight Dynamics*, part 1.
- **I believe the paper.** It names the variant and the book. I haven't seen the book itself.
- **It's within 1.4% of our light airplane's in all three.** So our dry inertia looks like a heavier airplane's, copied as a 172's. That's a guess from the numbers: `docs/coefficients.md` only says "Estimated".
- **So it doesn't count against the manufacturer's set,** which is still the only one here that's for a 172 and says where it came from.
- **Neither set is beyond doubt.** The heavier 182 has less roll inertia than the lighter 172, which is odd. Our own full tanks alone add 695 in roll, so I doubt the 182's has fuel in it.

**What would settle it is still an inertia worked out from a 172's own weights and arms,** and how much of the 838 kg is fuel. Not started.
