# The propeller charts, read a second time

**Status: done, 27 December 2026.** The lead asked for a second reading of two old reports, blind to the first
(m7-low-speed-thrust.md). My numbers and "What was measured" were committed at `cd71c4e1`, before I opened the
lead's note. "Beside the lead's reading" came after. This note fits nothing and proposes nothing.

- **NACA Report 640**, Hartman and Biermann, 1938: [the scan](https://ntrs.nasa.gov/citations/19930091715).
- **NACA Report 684**, 1940: [the scan](https://ntrs.nasa.gov/citations/19930091761).

## Moving: Report 640

**The chart is figure 8, on the report's page 5.** Its caption reads "Thrust-coefficient curves for propeller
5868-9, Clark Y section, 2 blades". So it's the two-blade one; the three-blade chart is figure 9 and the
four-blade one figure 13. Blade angles are at three quarters of the radius. The propeller is 10 feet across.

| V/nD | 15° | 20° | 25° |
|---|---|---|---|
| 0 (dashed) | 0.0989 | 0.1040 | 0.1127 |
| 0.1 (dashed) | 0.0951 | 0.1040 | 0.1100 |
| 0.2 | 0.0881 | 0.1036 | 0.1078 |
| 0.3 | 0.0777 | 0.1017 | 0.1059 |
| 0.4 | 0.0643 | 0.0929 | 0.1056 |
| 0.5 | 0.0492 | 0.0818 | 0.1039 |
| 0.6 | 0.0338 | 0.0692 | 0.0969 |
| 0.7 | 0.0183 | 0.0548 | 0.0871 |

**How well I can read it: ±0.0005.** I enlarged the page to 660 dots to the inch and let a small program find
the curve and the grid lines beside it. A curve's line is about 0.0005 thick.

**Three checks on the reading.**

- **The report prints one curve's numbers.** Its worked example (page 23) lists the 25° curve from V/nD 0.1 to
  0.8: 0.110, 0.1075, 0.1058, 0.1055, 0.1037, 0.0970, 0.0870, 0.0748. Mine are within 0.0003 of all of them. I
  traced the chart first and found the table after.
- **15° against its other two charts.** Efficiency (figure 5) times power (figure 6) over V/nD gives 0.0770, 0.0489
  and 0.0188 at 0.3, 0.5 and 0.7. I read 0.0777, 0.0492 and 0.0183.
- **20° the same way** gives 0.1012, 0.0810 and 0.0551. I read 0.1017, 0.0818 and 0.0548.

**The curves are dashed from 0 to about 0.2.** The report doesn't say why. The one set of test points it shows
(figure 4) starts at about 0.2, so I take the dashes as drawn on, not measured. At 0.2 the 20° and 25° curves are
just about where the dashes end.

**How fast it turned.** 1,200 turns a minute at 15° and 20°, 1,000 at 25° (table on page 3). That is a tip speed of
628 and 524 feet a second, so a tip Mach number of about 0.56 and 0.47, while the tunnel was below 115 mph.

## Standing still: Report 684

**The charts are figures 5 (thrust) and 6 (power), on the report's page 4.** Both captions say propeller 5868-9,
2 blades. The report plots each angle against the tip Mach number.

| Blade angle | Tip Mach number | Thrust coefficient | Power coefficient |
|---|---|---|---|
| 5° | 0.70 | 0.0492 | 0.0142 |
| 7½° | 0.70 | 0.0638 | 0.0200 |
| 10° | 0.70 | 0.0792 | 0.0283 |
| 12½° | 0.70 | 0.0904 | 0.0369 |
| 15° | 0.70 | 0.0971 | 0.0478 |
| 17½° | 0.70 | 0.1018 | 0.0601 |
| 20° | 0.70 | 0.1030 | 0.0724 |
| 25° | 0.60, where the curve ends | 0.1070 | 0.1082 |

**How well I can read them: ±0.0005** for both. The 20° curve ends at a tip Mach number of about 0.72.

**A trap in figure 6.** Its upright scale has two breaks. From 0.08 to 0.10 is one step of the grid, and so is 0.12
to 0.14; everywhere else 0.02 is two steps. Counting steps up from nothing gives 25° as 0.098. The right value is
0.108, and Report 640's power chart gives the same 0.108 at V/nD 0.

**The two reports at V/nD 0 don't agree everywhere.** This is 640's dashed end beside 684 at 640's own tip speed:

| Blade angle | Tip Mach number | Thrust, 640 | Thrust, 684 | Power, 640 | Power, 684 |
|---|---|---|---|---|---|
| 15° | 0.56 | 0.0989 | 0.0960 | 0.040 | 0.0435 |
| 20° | 0.56 | 0.1040 | 0.1040 | 0.066 | 0.071 |
| 25° | 0.47 | 0.1127 | 0.1070 | 0.108 | 0.108 |

The thrust differs by 3% at 15° and 5% at 25°, six to eleven times my reading. 684 measured at rest, and 640 seems
not to have. So 640's column for V/nD 0 shouldn't count as a measurement.

## What was measured

**Not the propeller's own thrust.** Both reports define the coefficient with the "effective thrust", T − ΔD. T is the
pull in the propeller's shaft, and ΔD is the "change in drag of body due to slipstream". So the extra drag that the
propeller's wind puts on the body behind it has already been taken off. The body's ordinary drag, at the same
airspeed with no propeller, has not.

**The body was a smooth engine nacelle, alone.** It's a sheet-metal fairing round a Curtiss Conqueror engine, oval,
43 inches deep, 38 wide and 126 long, on streamline struts. Its frontal area is about a ninth of the propeller's
disc. There was no wing, tail, windscreen or landing gear. The drag of nacelle and struts was about 59 pounds at
100 mph.

**684 used the same engine, nacelle, struts and frame, outdoors.** Its scale also felt the drag of five struts and
several wires in the propeller's wind. It says so on page 2 and again on page 10.

**Both reports say what to do for a whole airplane.** 640 (page 23) says corrections are needed where the body is
"greatly different" from this nacelle. The added drag of wing, tail and landing gear in the propeller's wind "should
also be considered", and it gives ΔD/D = 2.5 CT/J², where D is the drag without that wind and J is V/nD. 684 (page
10) says the same: an increment "should be deducted" for the other parts.

**So the chart's thrust is a middle thing.** It's less than the propeller's own pull, by the extra drag of a small
smooth nacelle. It's more than what a whole airplane would be left with, by the extra drag of everything else in the
propeller's wind.

## Beside the lead's reading

**The two readings agree. The largest difference is 0.0012, and it changes nothing that matters.** Report 640's chart,
the lead's first and mine second:

| V/nD | 15°, lead | 15°, mine | Difference | 20°, lead | 20°, mine | Difference |
|---|---|---|---|---|---|---|
| 0 | 0.099 | 0.0989 | −0.0001 | 0.104 | 0.1040 | 0 |
| 0.1 | 0.096 | 0.0951 | **−0.0009** | 0.104 | 0.1040 | 0 |
| 0.2 | 0.089 | 0.0881 | **−0.0009** | 0.104 | 0.1036 | −0.0004 |
| 0.3 | 0.078 | 0.0777 | −0.0003 | 0.102 | 0.1017 | −0.0003 |
| 0.4 | 0.064 | 0.0643 | +0.0003 | 0.093 | 0.0929 | −0.0001 |
| 0.5 | 0.048 | 0.0492 | **+0.0012** | 0.081 | 0.0818 | **+0.0008** |
| 0.6 | 0.033 | 0.0338 | **+0.0008** | 0.069 | 0.0692 | +0.0002 |
| 0.7 | 0.018 | 0.0183 | +0.0003 | 0.054 | 0.0548 | **+0.0008** |

**The bold ones are over my ±0.0005.** The lead reads to 0.001, so only 15° at 0.5 is over both together. The lead's note has no 25° curve.

**Report 684, at a tip Mach number of 0.7:** the lead has "about 0.102" for the thrust at 17½° and 20°, and I have
0.1018 and 0.1030. For the power the lead has about 0.059 and 0.072, and I have 0.0601 and 0.0724.

**What my numbers do in the lead's own sum** (`roll.py`, with only its table of readings changed):

| Blade angle | Standing thrust, times ours | With mine | Take-off roll | With mine |
|---|---|---|---|---|
| 17½° | 1.69 | 1.67 | 11.3% short | 9.3% short |
| 18½° | 1.56 | 1.54 | 5.8% short | 3.9% short |
| 20° | 1.39 | 1.38 | 2.0% long | 3.5% long |

At 18½° the extra thrust falls as 1, 0.71, 0.49, 0.33 and 0.14, where the lead's reading gives 1, 0.72, 0.51, 0.35 and 0.16.

**Can the reports' thrust be set beside ours?** Yes, scaled to meet ours at the climb, as the lead did. The plain
table is looser. The reasons:

- **The bookkeeping is the same.** On the strips' path the propeller's wind already adds drag to the wing, the tail
  and the fin, strip by strip. It adds none to the body element (`evaluate.rs`, the drag at `drag_point`). So our
  thrust has to carry the body's extra drag, as the reports' does.
- **The bodies differ.** By 640's own rule the extra drag is a fixed share of the thrust: the body's drag area over
  the propeller's disc. The nacelle and its struts come to 3%. Our body element, which has the landing gear in it,
  comes to 12% if all of it stood in the wind. Not all of it does.
- **So the plain table owes the body something, but not much.** The larger body could cost our thrust up to 9% more than
  the nacelle cost theirs. At rest ours is 41% lower. The finding stands.
- **Scaling at the climb takes the share out,** since by that rule it's the same at every V/nD.

**Two things still open:**

- **The rule takes the wind at full strength.** Close behind the propeller it's weaker, and more so at rest. By
  momentum theory that would make the true standing ratio higher, by 2% at most.
- **The fit may have put the body's share into its drag area (A3) and not into the thrust (A6).** Then our thrust at
  rest would come out too high, by at most that share, 5 to 12%. That's about G4's σ, at its worst. Nothing points that
  way: the glide is flown without power, and there the fit has too little drag, not too much.

**One thing for the review.** Below V/nD 0.2 both of us read dashes. At rest there's a real measurement to hold them
to: 684 agrees with 640's dashed end at 20°, and is 3% under it at 15°. Between 0 and 0.2 nobody measured anything.
The shape there is the report's drawing.

## How to do it again

The programs and what they printed are in `m7-propeller-charts/`; `out.txt` starts with the two scans' sha256.

```
pdftoppm -r 660 -gray -f 9 -l 9 -x 520  -y 4360 -W 2500 -H 2400 tr640.pdf g8      # figure 8
pdftoppm -r 660 -gray -f 8 -l 8 -x 627  -y 775  -W 1815 -H 1617 tr640.pdf e640    # figure 5
pdftoppm -r 660 -gray -f 8 -l 8 -x 818  -y 5280 -W 1452 -H 1386 tr640.pdf p640g   # figure 6
pdftoppm -r 660 -gray -f 8 -l 8 -x 880  -y 620  -W 1960 -H 2600 tr684.pdf h5      # figure 5
pdftoppm -r 660 -gray -f 8 -l 8 -x 3280 -y 600  -W 2000 -H 2920 tr684.pdf h6      # figure 6
python3 -I trace.py g8-09.pgm 40 150.5 10 2298 149.8 14
```

`trace.py` prints each curve 9 dots left and right of every upright line, and the table has the middle of the two.
`dashes.py` follows the dashed parts. `columns.py` prints where lines cross a column of dots; I worked the values out
from the grid lines just above and below each curve.
