# M7: sideslip, measured at full scale

By Claude2, 25 December 2026. **Status: a search for measurements, and one static comparison fixed here before it's run. Reported only: nothing in the model, the profile or a gate changes.** It follows m7-skid-or-roll.md's "What I'd
propose", item 1, which asked for the roll and the yaw from sideslip past the stall, and for the elevator's effect at large angles.

## The source

**[NASA TN D-7149](https://ntrs.nasa.gov/citations/19730016341)** (Greer and others, 1973), "Wind-Tunnel Investigation of Static Longitudinal and Lateral Characteristics of a Full-Scale Mockup of a Light Single-Engine High-Wing
Airplane". It's full size, in Langley's full-scale tunnel, at a Reynolds number of 2.8 million, about a 172's near the stall. α runs from −4 to 24° and sideslip to 8° each way, **with the fin on and off**, at zero, climb and take-off thrust.

| | The mockup | Ours |
| --- | --- | --- |
| Wing | 16.25 m², 11.20 m, 3° of washout, no struts | 16.2 m², 11.0 m, struts only as drag |
| Section | NACA 64₂A215 to 64₁A412 | NACA 2412 |
| Dihedral | 1.5° | 1.5° |
| Body and fin | A Cessna single's: a tall cabin, a slim tail cone, a swept fin (the report doesn't name it) | The loft's, a 172's |
| Heaviest weight | 3,800 lb | 2,300 lb |

**So it isn't a 172, but its body, fin and wing position are close,** and it's the only full-size one I've found.

## What it measured

Read by eye from its figures 13(a) and 16(a), once, zero thrust and no flap. Each is half the difference between 8° each way, per degree, times 10,000, in stability axes about its moment center (13.7% of the mean chord). Good to about 0.5 for C_n and
C_Y and 2 for C_l. **From 20° up the points scatter, and the report's own summary (figure 32) disagrees with my reads there, so I use nothing above 18°.**

| α | C_Y, whole and fin off | C_n, whole and fin off | C_l, whole and fin off | The fin's C_n |
| --- | --- | --- | --- | --- |
| 0° | −94, −55 | +13, −6 | −16, −10 | +19 |
| 4° | −94, −58 | +10, −6 | −15, −12 | +16 |
| 8° | −90, −61 | +9, −4 | −13, −13 | +12 |
| 12° | −89, −69 | +8, −2 | −17, −14 | +10 |
| 16° | −89, −77 | +8, +1 | −21, −18 | +7 |
| 18° | −87, −77 | +9, +2 | −26, −20 | +6 |

- **The body and wing give most of the side force,** 59% of it at α 0° and 87% at 16°.
- **The body turns the nose away from the wind** at low α, and takes back about a third of what the fin gives.
- **The fin loses two thirds of its yaw** between α 0 and 16°. The whole airplane's yaw changes much less, because the body's part goes away at the same time.
- **The rudder keeps its effect** to 16°, at 0.0009 to 0.0010 per degree with no thrust (figure 57). So 25° of rudder would hold about 30° of sideslip there, if both were straight lines that far. That's what the F 172N did for 3 s.

**What our model has instead, from its code:** the body is one drag force at one point, 0.19 m², and a rolling moment for the high wing. It has no side lift and no yaw. By hand its C_Y is −2 on this table's scale, against −55 to −77.

## The other two questions

- **The elevator at a tail α of 20 to 45°:** nothing at full scale. TN D-7149 shows the elevator's effect flat to α 20° (figure 50), where its tail hasn't stalled. NASA CR-3097 (used in m7-strip-rotary-balance.md) and
  **[NASA CR-3201](https://ntrs.nasa.gov/citations/19800023828)** (1980), another high-wing single, tested theirs deflected from α 8 to 90°, at a Reynolds number of 119,000. CR-3201's is a tail that moves whole. Those are the candidates.
- **Sideslip past 24°:** CR-3201 also has its airplane at 10° of sideslip from α 8 to 90° (figures A7 to A12), at that same small scale. I haven't read them.
- **The skid's vane:** below.

## The F 172N's vane, and one more of its flights

m7-skid-or-roll.md asked whether 44a's 5 to 8° of sideslip before its rudder went in was the vane's own error. If it was, the skid was really 19 to 28°. I read the sideslip in the report's other plots, by eye, with the wings about level and before
any rudder ([EASA.2008/03](https://www.easa.europa.eu/sites/default/files/dfu/EASA_REP_RESEA_2008_3.pdf), pages 127 to 134):

| Flight | Power lever | Speed | The vane's sideslip |
| --- | --- | --- | --- |
| 44a, 0 to 5 s | 45% | 65 to 58 kt | −1 to +2° |
| 5, 0 to 4 s | 47% | 56 to 50 kt | +3 to +4° |
| 82, 0 to 9 s | 49% | 67 to 65 kt | −1 to +3° |
| 90, 0 to 11 s | 57% | 77 to 68 kt | 0 to +3° |
| 66a, 0 to 11 s, 20° of flap | 65% | 58 to 44 kt | 0 to +4° |
| 69a, 0 to 5 s | **Idle** | 61 to 51 kt | **−4 to −2°** |
| 44a, just before the rudder | 45% | 48 kt | +8° |
| 5, just before it dropped a wing | 47% | 43 kt | +9° |

- **The vane has no fixed error of 5 to 8°.** Its zero is within about 4°, either way.
- **The sideslip grows as the speed falls with power on,** and it's the other way at idle. That's what a propeller does when the pilot doesn't correct for it, and in 44a and 5 the rudder stayed near 1 and 3°.
- **So the skid's 27 to 33° stands,** to about 4°. m7-skid-or-roll.md's way out, "if the vane read 8° high, the fin may be right", goes.

**Flight 90 held a sideslip for 8 s** (15 to 23 s): 17 to 18° of rudder, 17 to 23° by the vane, 62 to 54 kt, the heading within 4°. Its yaw balanced, then, at about 1° of sideslip for each degree of rudder. In K2 our model's nearest balance with 25° of
rudder was at 15°. Its bank was 12 to 17° to the left, and I can't square that with a steady heading and wind from the right, so I use its yaw only.

## The comparison, fixed before it's run

**The states:** our harness on the revised profile, no rates, 53.3 kt (the tunnel's 90 ft/s), no flap, controls at zero. α 0, 4, 8, 12, 16 and 18°, and sideslip 8° each way. The memory is settled at each. **The loads** are the wing's, the tail's,
the fin's and the body's. The propeller's and the engine's torque are left out, since the tunnel's thrust was zero.
They're moved to 13.7% of our mean chord and turned into stability axes, then halved and divided as the table's are. *Fin off* is the same less the fin's own.

**Predictions.** They aren't blind: I know K2, K3 and the body's code.

1. The body and wing's C_Y is under a fifth of the measured one at every α.
2. Fin off, our C_n is within 2 of zero at 0 to 8°, where the measured is −4 to −6.
3. Whole, our C_n is over 15 at 0 to 8°, where the measured is 9 to 13.
4. **Our fin keeps over 0.8 of its yaw from α 0 to 16°,** where the measured one keeps about 0.4.
5. Our C_l is within 4 of the measured at 0 to 8°, and under two thirds of it at 16 and 18°.

| Result | What follows |
| --- | --- |
| 1 to 4 hold | The body's side force and yaw, and what the body and wing do to the fin at high α, are missing from the model, with a full-scale measurement of each. I'd propose a sourced change for review, before the air fit is run for real if the lead agrees |
| 4 fails | The fin isn't too strong at high α, and the skid's yaw needs another cause |
| 5 fails low | The roll from sideslip is too small past the stall, not too large, so it isn't what rolled 44a over |
