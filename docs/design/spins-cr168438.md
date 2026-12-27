# Two recorded spins of a Cessna 172, read off the page

25 December 2026, by Claude3, at the lead's word. This is a second reading, made and sent to the lead before I'd opened Claude2's
(`m7-a-real-172-s-spins.md` on its own branch). It changes nothing in the simulator.

**Source:** figure 7.6 of [NASA CR-168438](https://ntrs.nasa.gov/citations/19820009604) (Renz, University of Kansas, 1981), pages 98
and 99: spins 9 and 10 of Cessna's own tests, plotted against time. The report isn't kept here, nor any picture from it.

- **The readings:** [spins-cr168438.tsv](spins-cr168438.tsv), every curve but one at 0.5 s steps. The side acceleration's is left out: it's a
  flat line at zero.
- **How they were made:** `scripts/spins/read_cr168438.py`, from the 300 dpi scan. It follows the ink of each curve and measures it from the time axis
  as that's drawn. I checked the traces by eye over the scan.

## What the report says

- Both spins are to the left: "2L" with 3/8 turn to recover, and "3L" with "3/8-".
- Both: 2240 RPM and 18 in at 10,000 ft, 36°F, 78 KIAS, entry "Wings Level", controls "Normal". "Cessna's latest model 172" (p. 91), with a spin
  chute and a boom on each wing tip for the vanes and airspeed.
- **Not said:** the weight, CG, fuel and flaps. Table 6.1's 1,913 lb is the university's own 172, in another test.
- **Not said: which way sideslip is positive.** Figure i.1 (p. xxiii) has +p right wing down, +r nose right and +rudder yawing left, and
  leaves alpha and beta out. The traces settle it, by my reasoning: beta rises 18° within 2 s of full left rudder, and goes up and down
  as p·sin(alpha) − r·cos(alpha) does. So +beta is wind from the right, as usual.

## The end of each turn

The figure doesn't mark turns. I added up the total rate from the rudder going in: 763° and 1,154° when it comes out, against Cessna's 2 and 3 turns
(720° and 1,080°). Each turn below is an equal share of that. Left boom / right boom:

| | Spin 9, turn 1 | Turn 2, recovery | Spin 10, turn 1 | Turn 2 | Turn 3, recovery |
| --- | --- | --- | --- | --- | --- |
| Time, s | 5.64 | 8.18 | 12.86 | 15.26 | 17.24 |
| KTAS | 90 / 89 | 114 / 114 | 94 / 91 | 115 / 116 | 129 / 132 |
| Alpha, ° | 54.5 / 13.9 | 48.9 / 6.3 | 54.5 / 14.1 | 50.0 / 7.1 | 44.1 / 5.3 |
| Beta, ° | −8.3 / −11.9 | −5.2 / −8.7 | +2.4 / −1.9 | −4.1 / −7.0 | −7.9 / −10.0 |
| p, q, r, °/s | −120, +16, −51 | −170, +28, −55 | −134, 0, −56 | −174, +31, −60 | −185, +41, −60 |
| Normal g | 0.8 | 2.0 | 1.1 | 2.1 | 2.4 |

**Reading error,** my estimate: 1.5 KTAS, 1° of alpha, 0.7° of beta, 6, 4 and 5 °/s in p, q and r, 0.3 g, 0.05 s. A curve within about 1.5°
of beta, 3° of alpha, 14°/s of p and r or 7°/s of q of its axis can't be told from it, and reads 0.

## Before anyone uses them

1. **Neither spin settles.** Airspeed climbs all the way, from about 67 KTAS at the rudder to 114 and 130, and mean alpha falls.
2. **Beta swings through each turn,** by 2.4° to 4° within a quarter second of most of these times. Over the last 2 s before recovery its mean is
   −4.3 / −7.0 in spin 9 and −6.0 / −8.8 in spin 10, with mean alpha 28.6° and 25.9°.
3. **The plotted yaw rate looks low.** The speeds and angles at the two booms give rates of their own. With the booms 11 m apart, the wing's span and
   an assumption, over those 2 s they give 1.1 times the plotted roll and 1.6 to 1.7 times the plotted yaw. The scale's digits are blurred,
   but both pages read as ±200. Wider booms would bring both down in the same proportion, so they can't explain it.
4. **The two readings agree** within what each gives as its error. At the end of spin 10's third turn: alpha 25° here and 26° there, beta −9° and −8°,
   p −185 and −178, q +41 and +42, r −60 and −55, g 2.4 and 2.5.
