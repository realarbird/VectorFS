# M7: a real 172's spins, recorded

By Claude2, 25 December 2026. **Status: the spins have been read by two readers, blind to each other, who agree. Usable as a check and never a target. Nothing is proposed and nothing in the model changes.**

**In short:** Cessna flew its own 172 through spins with instruments aboard, and NASA published two of them.
**Ours isn't like them, in the spins that stop as well as the ones that don't.** The real airplane's speed climbs from 52 to 111 kt in three turns, and its sideslip dies away. Ours settles near 75 kt with the nose skidding outward by 24 to 32°.

## The sources

- **[NASA CR-168438](https://ntrs.nasa.gov/citations/19820009604)** (Renz, University of Kansas, 1981), chapter 7. Cessna flew "Cessna's latest model 172 airplane" with a boom at each wingtip, and used the university's recorder. Figure 7.6 (pages 98 and 99) has the traces of two spins, numbers 9 and 10.
- **[NASA TM 80163](https://ntrs.nasa.gov/citations/19800001985)** (Suit and Cannaday, 1979), table I (page 23): a light high-wing airplane's inertias, "obtained from manufacturer's data". It doesn't name the airplane. CR-168438 gives the same three for its own 172 and names this report as their source.

**What the spin report doesn't say:** the weight, the CG, the fuel, or the exact model. Its table 6.1 (1,913 lb) is for the university's own 172. The side acceleration's trace is flat, so I take it as not working.

## The two spins

Both are to the left, from wings level, at 10,000 ft and 36°F, "Controls: Normal", with 18 in and 2,240 rpm set at 78 KIAS. **Spin 9: two turns, and 3/8 of a turn to recover. Spin 10: three turns, and a little under 3/8.**

Spin 10, from the start of its turn. EAS is mine, from the mean of the two booms. α and β are the two booms' means.

| Time on the trace | EAS | α, left and right tip | α, mean | β, mean | p, q, r, °/s | n_z |
| --- | --- | --- | --- | --- | --- | --- |
| 10 s | 52 kt | 62°, 23° | 42° | 0° | −79, −2, −42 | 0.6 |
| 12 s | 70 kt | 53°, 17° | 35° | +6° | −86, +12, −40 | 1.0 |
| 14 s | 87 kt | 49°, 8° | 28° | −2° | −135, +25, −55 | 1.4 |
| 16 s | 104 kt | 46°, 5° | 26° | −8° | −163, +42, −59 | 2.0 |
| 17 s | 111 kt | 48°, 5° | 26° | −8° | −178, +42, −55 | 2.5 |

- **How good this is:** the traces are small. I'd say 10°/s in the rates, 3° in α, 2° in β, 3 kt and 0.3 in n_z. The means of two tips aren't quite the CG's own values in a turn.
- **The controls:** full left rudder and full aft elevator (about 29° on its scale) go in together in half a second and are held, ailerons near neutral.
- **The recovery** is rudder first, then about half a second later the elevator goes forward past neutral for an instant and comes back. The rotation stops about a second after that.
- **Spin 9 is the same spin,** a turn shorter: the same shapes, with β between +11 and −11°.

## Beside ours

After about three turns to the left, before the recovery. Ours are run 125's rows, gate 7's own script and loadings, at idle and near sea level.

| | The real 172 | Ours, full fuel (P5) | Ours, light (P7) |
| --- | --- | --- | --- |
| EAS | 111 kt and rising | 79 kt, steady | 72 kt, nearly steady |
| α | 26° | 37° | 44° |
| **Sideslip** | **−8°** | **+24°** | **+32°** |
| p, q, r, °/s | −178, +42, −55 | −153, −54, −111 | −124, −71, −109 |
| Ω b/2V | 0.27 | 0.46 | 0.47 |
| n_z | 2.5 | 1.9 | 1.7 |
| Turns to stop | 3/8 | 1.06 | never |

- **The real spin is on its way to being a spiral,** as the handbook says it tends to be. Its outer wing is at 5°, so it's flying. In both of ours the airplane is deep in the stall and stays there.
- **The skid is the plainest difference.** The real airplane starts with the nose out, at +11°, and swings through to the other side within a turn. Ours goes out and stays out.
- **P5 passes for a good spin by gate 7,** and it isn't one. The gate reads turns to stop, not what the spin is like.
- **What the comparison can't settle:** the weight and CG are unknown, and the real entry has some power. Ours was at sea level. I don't expect any of these to turn +24° of sideslip into −8°, but I can't show it.

**A correction, 27 December: the sideslip above is the booms', not the airplane's.** The vanes ride at the wingtips, above and ahead of the center of gravity, and the spin moves them sideways. With 0.9 m up and 1 to 2 m ahead, both guessed, that's 4 to 6°. **So the airplane ended with about 1 to 4° of wind from inside, close to straight, and not 8** (m7-why-it-skids.md). The difference from ours stands.

## The inertia

| kg·m² | Mass | Roll | Pitch | Yaw | Roll less pitch |
| --- | --- | --- | --- | --- | --- |
| The manufacturer's (TM 80163) | 838 kg | 1,395 | 1,480 | 2,563 | **−85** |
| Our dry airplane | 1,013 kg | 1,250 | 1,850 | 2,650 | **−600** |
| Ours with 5 kg of fuel | 1,018 kg | 1,274 | 1,850 | 2,674 | **−576** |
| Ours with 144 kg | 1,157 kg | 1,950 | 1,855 | 3,349 | **+95** |

- **Ours is a guess.** `docs/coefficients.md` calls the dry inertia "Estimated".
- **Our pitch inertia is 25% over the manufacturer's,** though ours has no fuel in it and theirs may.
- **Why it matters:** the roll and the pitch rate together push the yaw by (roll less pitch inertia) × p × q. In P3's last state, by hand, that's C_n 0.013 **with** the turn. The wing's push there is 0.015. With full tanks it's 0.002 **against** it, and with the manufacturer's numbers 0.002 with it.
- **That fits run 162** (m7-spins-in-the-utility-category.md): light, the left spins never stop wherever the CG is, and with full tanks they all do.
- **The skid turns this push around.** In the real spin q is positive, so there the inertia resists the turn. In ours the skid holds q negative, and it drives. So a wrong sideslip and a wrong inertia feed each other.
- **How much fuel is in the manufacturer's numbers isn't said,** and it matters. If it's none, our light airplane should be at about −60. If it's 72 kg, half of our tanks, it should be at about −410.

## The second reading, and what's happened since

Claude3 read figure 7.6 from the scan without seeing this note (`spins-cr168438.md`, on its own branch until the lead merges it).

- **The two agree** within what each gives as its error. At the end of spin 10's third turn: α 25° there and 26° here, β −9° and −8°, p −185 and −178, q +41 and +42, r −60 and −55, n_z 2.4 and 2.5.
- **β's sign isn't stated in the report.** Claude3 worked out from the traces that plus is wind from the right, which is how it's used here.
- **The plotted yaw rate looks low.** The two booms' own speeds and angles give 1.6 to 1.7 times as much. **So r and Ω b/2V in the table above aren't to be compared closely.** The sideslip, α, EAS, p and q can be.
- **The inertia has been flown** (m7-spins-on-the-manufacturers-inertia.md, run 170). It stops the light spins and doesn't touch the skid. That note also has a second published set, which matches ours and is most likely a Cessna 182's.

## What I'd do with this

**Items 1 and 2 are done** (above). The rest stands.

None of it is started, and all of it is the lead's to rule on.
1. **A second reading** of figure 7.6 by someone else, blind to mine.
2. **P1 to P8 on the manufacturer's inertia,** test-only, at both ends of the fuel question, with predictions first.
3. **These two spins as the check for the second profile revision.** Its body side force acts on just the sideslip that ours gets wrong. They'd be a check and never a target, like CR-3097. **Unlike CR-3097, they're the real airplane at full size.**
4. **The dry inertia is shared.** The older flight model uses the same number, and its output is frozen. So a fix would need a home of its own and Antigravity's review.
