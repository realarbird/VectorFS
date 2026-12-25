# M7: the tailplane's shielding of the fin

By Claude2, 25 December 2026. **Status: sources, geometry and one static look (run 157). No form is chosen, and nothing in the model changes.** Follows m7-pitch-in-the-turn.md, "As flown", and the lead's order of 25 December.

**Why:** in the flights with the tail's rule, the fin decided how fast a spin stops, and ours is wrong in two ways that cancel. It drops most of the wind along its span, and nothing shields it from the tailplane. Fixing one alone makes it worse.

## In short

- **At P3's angle our whole rudder would stand in the tailplane's wake,** and today it gets full air.
- **The wake isn't dead air.** NASA's pressure taps show the fin above the tailplane driving the spin, and the fuselage below it holding the spin back. So a fin with its shielded part switched off would still resist too much.
- **Our fin has nothing below the tailplane,** and on a real 172 the rudder reaches down past it. That's a gap of its own, and no size for it has a source here yet.
- So the right fin probably resists P3's turn less than today's. **I'd expect G6 to fail by more, not less.**

## The sources

| Source | What it measured | What it assumed |
| --- | --- | --- |
| [CR-3097](https://ntrs.nasa.gov/citations/19790021974), the 172's shape | Yaw with the tailplane on and off (figures A61 and A67). In the fast turn the tailplane takes away 35% of the fin's yaw at α 30°, 70% at 40° and about 80% at 50 to 55° | – |
| [NACA TN 474](https://ntrs.nasa.gov/citations/19930081296) (Bamber and Zimmerman, 1933), a low-wing model on a spinning balance | The same, for five places of the tailplane. In the normal place, with 10° of outward sideslip and neutral controls, it takes away about 66% at 40°, 59% at 50° and 53% at 70° (figure 8, by eye once). A lower tailplane shields more, a higher one less | – |
| [NASA TP-2939](https://ntrs.nasa.gov/citations/19900001513) (Bowman, Hultberg and Martin, 1989), a low-wing trainer | **Pressures on the fin, tailplane and aft fuselage while turning.** At α 50° and 0.4 the fin's resultant is toward the spin with the tailplane on. The fuselage under the tailplane gives a large moment against it. Without the tailplane the fin resists strongly. At 20° the tailplane changes nothing | – |
| [NASA TM 4009](https://ntrs.nasa.gov/citations/19880003074) (Pamadi and Taylor, 1987), a strip method for a light airplane in a steady spin | Compared with rotary balance data for three tail positions | The wake is an ellipse behind the stalled tailplane, sized from flat plates. The fin's area inside it gives nothing, apart from a "secondary" side force that resists the turn. The shielding goes to nothing at the stall, by a straight line from α 40° |
| [TN 1329](https://ntrs.nasa.gov/citations/19930082166) (Neihouse, 1947) and [TN 1045](https://ntrs.nasa.gov/citations/19930081653) | Whether spin-tunnel models recovered | The wake lies between two lines, from the tailplane's leading edge and its trailing edge. [TN D-6575](https://ntrs.nasa.gov/citations/19720005341) gives them: 60 and 30° for a spin at α 45°, and 45 and 15° for one at 30° |

- **How far to trust the wake lines:** TP-2939 says that NASA's spin program found the rating built on them "inaccurate and misleading". That's about predicting a recovery. The lines themselves are an assumption in every source.
- **The first two rows agree on the size:** a tailplane in the normal place takes away half to four fifths of the fin's yaw at spin angles.
- **TN 474 also found the tailplane's own nose-down moment nearly twice what was computed,** with no sideslip. That's a second source pointing the way the tail's rule goes. Its computation isn't ours, so it's no more than that.

## Our geometry

The share of each fin strip's area in the wake, root to tip, by hand from the profile's fin and the tailplane's middle chord. The lines are carried to other angles as the wind's direction plus and minus 15°, which gives TN D-6575's two cases exactly:

| α | By | The eight strips | The fin | The rudder (the last 28% of chord) |
| --- | --- | --- | --- | --- |
| 30° | The lines | 0.45 0.37 0.27 0.15 0.03 0 0 0 | 0.19 | 0.54 |
| 30° | The ellipse | 0.44 0.31 0.10 0 0 0 0 0 | 0.14 | 0.37 |
| 45° | The lines | 0.52 0.50 0.48 0.45 0.42 0.38 0.33 0.27 | 0.44 | **1.00** |
| 45° | The ellipse | 0.58 0.53 0.47 0.38 0.25 0.06 0 0 | 0.33 | **0.72** |
| 60° | The lines | 0.57 0.60 0.63 0.67 0.71 0.77 0.84 0.92 | 0.69 | 1.00 |
| 60° | The ellipse | 0.67 0.68 0.68 0.68 0.67 0.64 0.59 0.52 | 0.65 | 1.00 |

- **It covers less of the fin than the tunnel's loss:** 33 to 44% of the area at 45°, where CR-3097 loses 70 to 80% of the yaw. That fits TP-2939: the shielded part doesn't just go quiet.
- **The rudder is covered first,** as it's at the back. CR-3097's rudder fades out by about 50° too.
- **Our fin's root is 0.17 m above the tailplane** and nothing is below it. That missing area would be outside the wake, and it matters most with full opposite rudder. I need a drawing with a scale before I give it a size.

## A static look at P3 and P7: expected before its code

In the last states of P3 (today) and P7 (today, with the tail's rule, with the first rule):

- **A. The lead's reason for P7,** from the textbook: in a steady spin the air's nose-down moment is balanced by the inertia's nose-up one, so more nose-down moment has to be met by a faster turn. Both are printed as C_m and in N·m.
- **B. The rudder:** the fin's C_n from neutral to full against the turn, today and with the whole-wind rule on the fin.

**Expected:**
1. The two moments balance within 5% in all four states.
2. The nose-down moment in N·m is 1.15 to 1.25 times today's in P7 with the tail's rule, and 1.4 to 1.55 times with the first rule. By hand, p·r goes up 1.20 and 1.48 times.
3. In P3 the rudder gives +0.002 to +0.005 against the turn today. In P7 with either rule it gives under +0.002.
4. The whole-wind rule on the fin raises the rudder's effect by less than it raises the fin's whole C_n.

**What it decides:** if 1 or 2 fails, the lead's reason isn't what makes P7 flatter, and that's said in both notes. If they hold, more nose-down moment can't by itself end these spins. 3 and 4 only say how much rudder there is to shield. **Nothing here chooses the form.**

### As run

Once at `a145dc99`, its output committed unread (`m7-strip-runs/157-last-states-pitch-and-rudder.txt`).

| | P3, today | P7, today | P7, the rule on the tail | P7, the first rule |
| --- | --- | --- | --- | --- |
| α, turn | 44°, 190°/s | 44°, 191°/s | 54°, 210°/s | 66°, 244°/s |
| The air's nose-down moment | 6,310 N·m | 6,336 | 8,138 | 10,448 |
| The inertia's nose-up moment | 6,308 | 6,348 | 8,102 | 10,440 |
| C_m | −0.351 | −0.353 | −0.695 | −1.593 |
| The fin's C_n against the turn, full opposite rudder | +0.032 | +0.032 | +0.037 | +0.049 |
| **What the rudder adds, neutral to full against** | **+0.0026** | +0.0026 | +0.0016 | **−0.0008** |
| The same, with the rule on the fin | +0.0032 | +0.0032 | +0.0018 | −0.0016 |

| Expected | |
| --- | --- |
| 1. The moments balance within 5% | Held, within 0.5% |
| 2. 1.15 to 1.25 times today's moment, and 1.4 to 1.55 | **Failed: 1.28 and 1.65.** I'd used p·r alone and left out the product of inertia. It adds 249 and 970 N·m, which accounts for all of the difference |
| 3. The rudder +0.002 to +0.005 in P3, under +0.002 in P7 with either rule | Held |
| 4. The rule raises the rudder's effect by less than the fin's | Held in three. In the fourth the rudder is reversed, and both double |

- **By the table as I wrote it, 2 failing counts against the lead's reason. I think the table was at fault and not the reason:** the balance is exact, and only my hand number was wrong. The lead should judge that.
- **So a harder nose-down moment is met by a faster turn at a higher α.** The airspeed falls too, so C_m has to rise by far more than the moment does. By itself it can't end these spins. The yaw decides.
- **In P3 the rudder is only 8% of what the fin gives against the turn.** Shielding all of it takes away 0.0026. The fixed fin is what counts, and that's the part TP-2939 found driving the spin above the tailplane.

## What's open before a form is frozen

1. **Which source sets the form.** TM 4009's ellipse, with nothing inside it, is the only complete method here. TP-2939 and CR-3097 both say that's too kind: at α 50° and 0.45 the tunnel's fin drives the turn by 0.006. A driving pressure would need numbers from TP-2939's charts, for a low-wing trainer.
2. **The fin and rudder below the tailplane.** It needs a drawing of the real tail with a scale.
3. **What's flown,** by the lead's order: today, the tail's rule alone, the tail and the shielded fin, and the shielded fin alone.
