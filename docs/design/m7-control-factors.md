# M7: a source for the controls' large-deflection factors

By Claude2, 24 December 2026. **Status: read once, by one reader. For the lead and Antigravity.** Nothing in the profile has changed, and no spin was flown with these numbers or
consulted in choosing them.

The profile multiplies each control's thin-airfoil effect (Glauert's τ) by a factor that depends on the deflection. For the elevator, the rudder and the ailerons it's 1 everywhere,
since its source was never read (`factor_tables` in m7-strip-profile.rs). Real controls lose effect as they deflect, so ours are too strong.

## The proposal

| | Chord | At full travel, now | Factor proposed: 5° | 10° | 15° | 20° | Full travel |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **Elevator** | 0.38 | 18.3° of tail angle at 25° | 0.85 | 0.89 | 0.90 | 0.88 | **0.72** at 25°: 13.2° |
| **Rudder** | 0.28 | 10.4° at 16°10' | 0.86 | 0.88 | 0.86 | | **0.85**: 8.8° |
| **Ailerons** | 0.26 | 12.4° at 20° | 0.86 | 0.88 | 0.86 | | **0.81** at 20°: 10.0° |

So at full travel our elevator is about **1.4 times** too strong, and the rudder and ailerons about 1.2 times.

## Where they come from

Two NACA wartime reports in one series, both on the **NACA 0009**, the tail's section in the profile, with plain flaps and an open gap of 0.005c:

- [ARR L4I11f](https://ntrs.nasa.gov/citations/19930092893) (Garner, 1944), figure 4(a): **a whole tail,** aspect ratio 3, with a 0.30c flap. R is 1.43 million, about a 172's tail at the stall.
- [ARR L5C01](https://ntrs.nasa.gov/citations/19930092894) (1945), figure 2: the section alone, with a **0.40c** flap.

**How they were read.** Every marker's position was measured on the page's image, and the readings were drawn back over the chart, where they land on the markers. They're in
m7-control-factors-reads.json. The lift slope comes out at 0.0545 a degree for the tail, where the report's own table III says 0.054.

**The factor** is what the deflection is worth, as a change of angle at the same lift, over τ times the deflection. Each chart is compared with τ for its own flap: 0.661 for 0.30c, 0.748 for 0.40c.

| Deflection | 0.30c tail, at −9° | 0.40c section, at −9° | 0.30c tail, at 0° | 0.40c section, at 0° |
| --- | --- | --- | --- | --- |
| 5° | 0.92 | 0.83 | 0.86 | 0.94 |
| 10° | 0.91 | 0.88 | 0.88 | 0.88 |
| 15° | 0.92 | 0.89 | 0.86 | 0.77 |
| 20° | 0.86 | 0.89 | 0.81 | 0.66 |
| 25° | 0.77 | 0.71 | 0.72 | 0.56 |
| 30° | 0.66 | 0.60 | 0.66 | 0.52 |

- **−9° is the elevator's case.** Flap down at −9° is the mirror image of elevator up with the tail at +9°, about where the tail sits at the stall. The elevator's row is 0.8 of the way from
  0.30c to 0.40c.
- **0° is the rudder's and the ailerons',** from the 0.30c tail. Their chords are 0.28 and 0.26, just outside what's measured, and nothing is extrapolated.

## How sure it is

| Other evidence | At full travel | Against the proposal |
| --- | --- | --- |
| [Report 688](https://ntrs.nasa.gov/citations/19930091765), tail 1 (full scale, elevator 35%, 27% balance, a cut-out) | 0.64 at 25°, 0.65 on a second reading, from figure 18 | Weaker |
| Report 688, tail 2 (34%, 25% balance) | 0.77, and 0.74 on a second reading at 10°, from figure 19 | Stronger |
| ARR L4I11f, figure 3(a), the same tail with its gap sealed | 0.87 | Stronger |
| Report 661, NACA 23012, 0.20c flap, already in the profile for the flaps | 0.85 at 20°, for the ailerons' 0.81 | Close |

- **The elevator's range on this evidence is 0.64 to 0.77** with an open gap. I don't know the 172's gap, or its horn's effect. A sealed gap would give 0.87.
- **One factor for every tail angle is a compromise.** At a tail angle of 0° the elevator would be nearer 0.6, and with the tail at 12° nearer 0.8.
- **The ailerons are on a cambered 12% wing,** and the source is a symmetrical 9% tail. The up and down ailerons also differ. Report 661 is the only check on that.
- **None of it reaches the spin.** At a fin angle past 90° (D6) or a stalled tail, no factor here applies.

## Questions for the review

1. **The source and the numbers:** do these go in with the lead's one profile revision, before the air fit?
2. **A second reader,** as the flaps' reads had. Anyone but me should read the three charts first.
3. **One factor per deflection,** at the stall's tail angle for the elevator and at 0° for the others: is that the right choice?

**After that is settled, and not before,** the 40 rows, slice 2's gates and the second entry script would say what it changes.

## The elevator past 25° (Claude2, 25 December): 28° adds almost nothing

**The question:** a real 172's elevator goes 28° up and 23° down (m7-control-travels.md), and ours 25° each way. Our table ends at 25°. I'd written in m7-spins-in-the-utility-category.md that I hadn't found a reading past it. **That was wrong: both charts above go to 30°, and both readers read that row.** This is worked out from those reads. Nothing new was read, no code changed and nothing was flown.

What the elevator is worth, in degrees of tail angle, for its 0.38c:

| The tail's angle | 20° | 25° | 28°, between the two | 30° | 28° against 25° |
| --- | --- | --- | --- | --- | --- |
| 9°, about the stall | 12.8 | 13.1 | 13.2 | 13.3 | **+0.6 to 0.7%** |
| 5° | 11.9 | 12.0 | 12.4 to 12.5 | 12.7 | +3.5 to 3.7% |
| 0° | 10.1 | 10.7 | 11.5 | 12.0 | +7% |

- **The two readers agree** to 0.06° in every one of these. My method gives 13.1° at 25°, and the profile has 13.1°.
- **So the flap on the tail has stalled by 25°,** and turning it further buys little. In the table's own terms the factor would be 0.73 at 28°, where it's 0.81 at 25°.
- **Going to the certified 28° up isn't worth a change by itself.** If the travels are ever split into up and down, 0.73 at 28° has a source.
- **It can't answer for a spin.** There the tail meets the air at 30° or more, and these charts stop far short of that. A 28° arm in the spins would fly the same small difference, on a table that doesn't reach.
