# M7: the tailplane's shielding of the fin

By Claude2, 25 December 2026. **Status: run and flown (runs 157 to 160). With the drawn fin in the wake, five spins stop sooner and three wind up into a flat spin, so it isn't offered by itself. Test-only, and nothing in the model changes.** Follows m7-pitch-in-the-turn.md, "As flown", and the lead's order of 25 December.

**Why:** in the flights with the tail's rule, the fin decided how fast a spin stops, and ours is wrong in two ways that cancel. It drops most of the wind along its span, and nothing shields it from the tailplane. Fixing one alone makes it worse.

## In short

- **At P3's angle our whole rudder would stand in the tailplane's wake,** and today it gets full air.
- **The wake isn't dead air.** NASA's pressure taps show the fin above the tailplane driving the spin, and the fuselage below it holding the spin back. So a fin with its shielded part switched off would still resist too much.
- **Our fin stands over half a meter too far forward,** and has nothing below the tailplane. Two drawings agree on that. On a real 172 the rudder reaches down past the tailplane.
- So the right fin resists P3's turn less than today's. **Flown, it makes three spins far worse and five better.** Our wing pushes the turn along, and today's fin was hiding that.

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
- **Our fin's root is 0.17 m above the tailplane** and nothing is below it. That missing area would be outside the wake. It's measured in "Our fin stands in the wrong place".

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

## Our fin stands in the wrong place

The lead scaled the 172S handbook's side view (172SPHAUS-05, figure 1-1, sheet 2, by its 27 ft 2 in length), and asked me to check it against CR-3097's own drawing of its model. I scaled that one (figure 5) by its 123.57 cm. **The two agree, and ours doesn't:**

| | Ours | The handbook's | CR-3097's model, full scale |
| --- | --- | --- | --- |
| The fin's mean quarter chord, aft of the tailplane's root leading edge | **0.13 m** | 0.70 m | 0.60 m |
| Its top above the tailplane | 1.73 m | 1.54 m | 1.49 m |
| Its area above the tailplane, as cut into strips | 1.80 m² | 1.33 m² | 1.48 m² |
| Rudder below the tailplane | none | 0.079 m² | 0.108 m² |
| The wake's share at α 40, 45, 50° (the ellipse) | 0.25, 0.33, 0.43 | **0.64, 0.82, 0.96** | 0.63, 0.80, 0.94 |

- **Our tailplane is about right:** its root's leading edge is 3.87 m behind the CG, and the model's is 4.06 m. It's the fin that's too far forward, by over half a meter.
- **The lead's shares and mine differ.** By the lines at 45° the lead has 0.84 of the drawn fin and I have 0.99, for our fin 0.33 and 0.44. A front line 5 to 10° lower gives the lead's, so the lines are touchy. The form below doesn't use them.
- **So most of the difference from the tunnel's 70 to 80% may be where the fin stands.** That's what the next look tests.

## The form, fixed before its code

By the lead's ruling of 25 December: TM 4009's ellipse, nothing inside it, and the whole-wind rule outside it.

1. **The wake.** For a tailplane of root chord c at angle α: an ellipse 3.8c·sin α long and √2·c·sin α wide, along the wind, starting 1.4c·sin α ahead of the chord's middle. From the stall to 40° each strip's share rises in a straight line from nothing to its share at 40°.
2. **α is the wind's angle on the centerline at the tailplane,** from the airplane's motion and its turning, without downwash. In the tunnel's spin that's the airplane's α, which is what TM 4009 uses. In a real one the nose's own pitching changes it: about 36° in P3, not 44°.
3. **A strip's force and moment are multiplied by its clear share.** The solve never sees the wake.
4. **The rule outside:** as offered for the tail.
5. **The rudder below the tailplane** is a flat plate outside the solve, as a strip surface can't step in chord. 0.079 m² at 1.02 m aft and 0.07 m below, turning with the rudder. Its force is square to it, by the whole wind's pressure. The coefficient has the shape of TM 4009's figure 26, set to a square plate's 1.17 at 90°: 0, 0.71, 1.14, 1.57 and 1.17 at 0, 10, 20, 35 and 38°, then flat.
6. **The drawn fin** is two panels with 3 and 5 strips: root, break and tip 0.19, 0.696 and 1.54 m up; leading edges 0.159, 0.284 and 1.000 m aft; chords 1.121, 1.140 and 0.663 m. The drawing's points are turned 3.5° to the body's axes, the tailplane's own setting in CR-3097. Its rudder is 0.325 of the chord, the drawn areas' ratio.
7. **The model's own fin,** for the comparison with the tunnel only: 0.089, 0.615 and 1.49 m up; −0.190, 0.250 and 0.980 m aft; chords 1.445, 1.157 and 0.654 m; rudder 0.36; the plate 0.108 m², 1.00 m aft and 0.14 m below.

**Left out, on purpose:** TM 4009's secondary side force (TP-2939 found the opposite sign); a driving pressure in the wake; the fuselage under the tailplane; and any shift of a strip's force toward its clear part. The rudder's share is its strip's, so on our own fin its shading is understated.

**Fixed beforehand, by the lead:** if P3 doesn't stop with the ellipse, a driving pressure could only make it worse, so it isn't needed. If P3 does stop, nothing is claimed until one is flown.

## The static look: expected before its code

The tunnel's spin at α 30 to 55°, at 0.45 and 0.85, and P3's last state. The rule is on the fin throughout. C_n is the fin's, the plate's in it, negative against a clockwise turn.

| | Expected |
| --- | --- |
| 1. The drawn fin, no wake | 0.75 to 1.05 times ours at α 40 to 55° |
| 2. The drawn fin in the wake, at 0.85 | −0.017 to −0.027 at 30°, −0.009 to −0.016 at 40°, −0.004 to −0.009 at 50 and 55°. The tunnel has −0.0185, −0.012, −0.011 and −0.0125 |
| 3. The same at 0.45 | It still resists at 40 to 55°, by 0.003 to 0.012. The tunnel's drives, by 0.0015 to 0.010 |
| 4. Our own fin in the wake | Loses 20 to 50% at 40 to 50°, where the tunnel loses 70 to 81% |
| 5. The model's own fin | Within 25% of the drawn one's, or within 0.003 |
| 6. P3's last state, full opposite rudder | The drawn fin in the wake gives +0.012 to +0.024, where today's gives +0.032 |
| 7. The rudder there, neutral to full against | Under +0.002 |

| Result | What follows |
| --- | --- |
| 2 holds and 4 holds | Where the fin stands explains most of the tailplane's effect in a fast turn. It isn't a proof, and nothing is set by it |
| 2 fails toward too much force | The wake isn't enough by itself, and a driving pressure is missing from the form |
| 3 holds | The form is too kind at P3's rate, about 0.5. That goes in the request |
| 6 holds | P3's whole yaw, +0.015 today, falls to about nothing, so I'd expect it not to stop |

The flights' predictions are written after this look and before any flight. **Nothing in the form changes after a result.**

### As run

Once at `928e5790`, its output committed unread (`m7-strip-runs/158-drawn-fin-and-wake.txt`). C_n against a clockwise turn is negative.

| α, Ω b/2V | The tunnel, no tailplane | The drawn fin, no wake | The tunnel, behind the tailplane | **The drawn fin, wake and plate** | Our fin, the wake |
| --- | --- | --- | --- | --- | --- |
| 30°, 0.85 | −0.0285 | −0.0299 | −0.0185 | **−0.0222** | −0.0320 |
| 40°, 0.85 | −0.0400 | −0.0332 | −0.0120 | **−0.0164** | −0.0265 |
| 50°, 0.85 | −0.0570 | −0.0379 | −0.0110 | **−0.0058** | −0.0220 |
| 55°, 0.85 | −0.0640 | −0.0374 | −0.0125 | **−0.0047** | −0.0188 |
| 40°, 0.45 | −0.0165 | −0.0305 | +0.0015 | **−0.0163** | −0.0249 |
| 50°, 0.45 | −0.0235 | −0.0354 | +0.0060 | **−0.0039** | −0.0283 |
| 55°, 0.45 | −0.0275 | −0.0270 | +0.0100 | **−0.0027** | −0.0198 |

| Expected | |
| --- | --- |
| 1. The drawn fin 0.75 to 1.05 times ours, no wake | **Failed at 55° and 0.45,** 0.64. The other five held |
| 2. The wake at 0.85 | **Failed at 40° by 0.0004.** Held at 30, 50 and 55° |
| 3. Still resists at 0.45, by 0.003 to 0.012 | **Failed at both ends:** 0.016 at 40° and 0.0027 at 55°. It resists at all three, where the tunnel's drives |
| 4. Our fin loses 20 to 50% at 40 to 50° | Held: 23 to 42% |
| 5. The model's own fin near the drawn one's | Held |
| 6. P3: +0.012 to +0.024 | Held: +0.0226, 0.0029 of it the plate's |
| 7. The rudder under +0.002 | Held: +0.0011 |

- **Where the fin stands does most of it.** In the wake our fin keeps 58 to 77% of its yaw at 40 to 50°. The drawn one's strips keep 4 to 46%.
- **The form isn't right at either rate.** At 0.85 it gives half the tunnel's or less at 50 and 55°, so there it shades too much. At 0.45 it resists where the tunnel's fin drives, so there it's too kind.
- **The whole-wind rule by itself is too strong at 0.45** and too weak at 0.85 from 50°, against the tunnel's fin with no tailplane. The wake hides most of that.
- **P3's whole yaw falls from +0.0150 to +0.0055,** not to nothing. I'd still expect it not to stop.

### The lead's four points

They came while run 158 was being made, and I'd read it before I read them. **So the first point's two rows weren't fixed beforehand,** and they're marked that way.

1. **The missing rows.**
   - If our own fin had lost 60% or more, its place wouldn't matter and the case for moving it would rest on the drawings alone. It lost 23 to 42%.
   - If the wake leaves too little force, the ellipse shades too much, and the rule fixed beforehand about a driving pressure doesn't apply. **Against the tunnel that's so at 50 and 55° and 0.85, and not at 0.45.** P3 turns at about 0.5, so there the rule stands. P7 with the tail's rule turns faster, so nothing is claimed for it.
2. **The wake drifting sideways.** TM 4009 has it: the half tailplane on the outside of the spin has its wake "pushed towards the vertical tail" and the other's "is swept away". It takes the shielded area as independent of the turn's rate. That's assumed here too. Run 159 prints how far it drifts in P3.
3. **The plate's coefficients** are TM 4009's figure 26, which it draws from Hoerner's square plate. It gives no Reynolds number. The 1.17 at 90° is Hoerner's from memory, as I couldn't settle the figure's reference area. The real piece is about 0.25 by 0.4 m, so a square is only near it, and its Reynolds number in P3 is about a million.
4. **Ordinary flight:** run 159.

**Run 159, expected before its code:**

| | Expected |
| --- | --- |
| A. The fin's C_n per degree of sideslip, level at 70 kt, the plate in it | The drawn fin gives 0.85 to 0.95 times ours |
| B. P3's share in the wake | 0.50 to 0.60 of the drawn fin, with α at the tailplane 34 to 38° |
| C. The ellipse at P3's own angle in place of the straight line | Moves P3's fin by less than 0.003 |
| D. The drawn fin, wake and plate, at 0.65 | −0.013 to −0.020 at 40°, −0.003 to −0.007 at 50 and 55°. The tunnel has −0.004, +0.0025 and +0.006 |

If C fails, P3's flight leans on the straight line, and the request says so.

**Run 159, as run** at `0f6a2a5e`, committed unread (`m7-strip-runs/159-drawn-fin-level-and-p3-wake.txt`):

| | Result |
| --- | --- |
| A | **Failed, by a little:** 0.97 times ours. The fin alone is 0.88, and the plate adds 0.10. With both, the airplane's yaw stiffness is 3% less, +14.65 against +15.05 (× 10⁻⁴ per degree) |
| B | Held: 0.53 of the fin, at α 35.2°. By strip, root to tip: 0.83 0.78 0.68 0.60 0.51 0.37 0.12 0 |
| C | Held: the ellipse at that angle covers 0.49 and moves the fin's C_n from +0.0226 to +0.0247. So the straight line isn't what decides P3 |
| D | Held: −0.0151, −0.0047 and −0.0036 at 40, 50 and 55°. All three resist, where the tunnel's fin gives −0.004, +0.0025 and +0.006 |

- **The plate's part in level flight is probably too much.** The figure's straight line from 0 to 10° is steeper than a piece this low would have. It's a tenth of the fin's.
- **The sideways drift matters for the top of the fin.** In P3 the wind at the tailplane goes 1.42 m aft and 1.76 m sideways for each meter up. So by straight lines, the air reaching the fin more than 0.98 m above the tailplane passed outside its tip. TM 4009's assumption shades those three strips
  a little, 0.37, 0.12 and 0, about a tenth of all the shading in P3.

## The flights: expected before their code

Gate 7 revision 1's 27 flights, four ways, by the lead's order:

1. today;
2. the tail's rule alone, as offered;
3. the drawn fin, with the wake, the plate and the rule outside the wake. No rule on the tail;
4. both.

**All of G1 to G6 are read,** as a moved fin changes every flight. The handbook's rows aren't flown here.

**One fault of the form, known beforehand.** The wake starts when the wind's angle at the tailplane passes the section's stall, 12.3°, without the wing's downwash. In an ordinary stall the downwash still keeps the tailplane flying there. So at an α of 16 to 20° the form shades up to about 0.18 of the drawn fin too early.

| | Expected |
| --- | --- |
| 1. Ways 1 and 2 | Run 154's first two, line for line |
| 2. G1 to G5 with the drawn fin | All hold, with small changes in every flight |
| 3. P3 and P7, way 3 | Neither stops |
| 4. P1, P2, P5 and P6, way 3 | All stop, in 1.1 to 3 times today's turns (0.59, 0.46, 1.06, 0.75) |
| 5. P4 and P8, way 3 | Slower than today's 1.44 and 2.67, or never |
| 6. P7, way 4 | Never stops, faster and flatter than today |
| 7. P3, way 4 | Slower than way 2's 3.32 turns, or never |
| 8. G6 | Fails by more than today in ways 3 and 4 |

| Result | What follows |
| --- | --- |
| 3 to 8 as expected | A more honest tail makes our spins harder to stop. The stop is then missing something else: the wing's drive in the turn, or the driven fuselage. The request says it that way round, with P7 first |
| P3 stops in way 3 or 4 | Nothing is claimed until a driving pressure in the wake is flown |
| 2 fails | The drawn fin costs a stall or skid gate. That's reported before anything about spins |
| 1 fails | The code changed something it shouldn't. Stop and find it |

## As flown

Once at `ae304391`, its output committed unread (`m7-strip-runs/160-gate-7-drawn-fin.txt`). Turns to stop after the first recovery action. G6 judges P1 to P4 and allows one turn.

| Spin | 1. Today | 2. The tail's rule | 3. The drawn fin in the wake | 4. Both |
| --- | --- | --- | --- | --- |
| P1, left, 1 turn, full fuel | 0.59 | 0.59 | 0.33 | 0.33 |
| P2, right, 1 turn, full fuel | 0.46 | 0.48 | 0.19 | 0.19 |
| P3, left, 1 turn, light | never | 3.32 | **never, and it goes flat** | **never, and it goes flat** |
| P4, right, 1 turn, light | 1.44 | 1.24 | 1.20 | 0.99 |
| P5, left, 3 turns, full fuel | 1.06 | 0.99 | 0.56 | 0.56 |
| P6, right, 3 turns, full fuel | 0.75 | 0.73 | 0.26 | 0.27 |
| P7, left, 3 turns, light | never | never | **never, and it goes flat** | **never, and it goes flat** |
| P8, right, 3 turns, light | 2.67 | 1.79 | **never, and it goes flat** | **never, and it goes flat** |
| G6 | fails P3, P4 | fails P3, P4 | fails P3, P4 | fails P3 |

| Expected | |
| --- | --- |
| 1. Ways 1 and 2 are run 154's | Held, line for line. No evaluation was refused in any way |
| 2. G1 to G5 hold with the drawn fin | Held, all of them. The stalls' breaks move by up to 0.8 s and their recoveries by under 0.03 s |
| 3. P3 and P7 don't stop in way 3 | Held |
| 4. P1, P2, P5 and P6 take 1.1 to 3 times as long | **Failed, all four.** They stop in 0.34 to 0.55 of today's turns |
| 5. P4 and P8 slower, or never | **P4 failed:** 1.20 against 1.44. P8 held |
| 6. P7 never stops in way 4, faster and flatter | Held |
| 7. P3 in way 4 slower than 3.32 turns, or never | Held |
| 8. G6 fails by more | **Failed as a count:** two, and then one, against today's two. By how badly, it's much worse |

**What got worse, first:**

- **P3, P7 and P8 wind up into a flat spin.** All three have light fuel. At the end α is 85 to 89° and the turn 520 to 631°/s, in way 3 and in way 4. **P8 stops today and doesn't with the drawn fin.** No 172 is known to do that, and nothing here says one would.
- **The end of those flights is outside everything we have.** The tunnel stops at Ω b/2V 0.85 to 0.9. These pass 0.9 after 0.4 to 2.8 turns of recovery and end at 3.3 to 5.
- **The form is at its worst there.** TM 4009 takes the wake as independent of the turn's rate. At 500°/s the air at the tail goes mostly sideways and
  would carry the wake off the fin. The secondary force that was left out grows with the rate, too, and it resists. So the flat spins show that the form runs away and not what an airplane does.
- **Failing G6 doesn't rest on that.** P3 has made 2.8 and 2.7 turns when it leaves the tunnel's range, and one is allowed.

**What got better:** the four spins with full fuel stop in 0.34 to 0.55 of today's turns, and P4 a little sooner. They also enter more gently: at the first recovery action they turn at 111 to 183°/s, where today it's 133 to 195. The rudder that starts the spin is in the wake as well. I haven't tested that as the reason.

**What it means:**

- **Today's fin holds back a push from the wing.** In run 158 our wing drives the turn at every angle, by +0.0002 to +0.0218, and the tunnel's airplane without its fin resists at every one. Take away the fin's extra grip and, with light fuel, the wing wins.
- **That push may be real at full scale.** The lead's changes to the wing's drag, pull and twist, and the stabilizer's, are already in the profile flown here. m7-wing-in-the-turn.md found that most of what's left is the tunnel's small scale, and that nothing measured says what a
  full-size airplane does there. So I don't call the wing wrong.
- **What's still missing would have to resist the turn or the skid.** P3 spins with 30° of sideslip, and our body hardly resists one. The second profile revision gives it a push in a sideslip. It's waiting for Antigravity (bus `d0536b38`), so it has no code and hasn't been flown with this.
- **So neither the drawn fin nor the wake is offered by itself.** By the table fixed beforehand, 3 to 8 didn't all come out, so its first row doesn't apply as written.
- **A next step I'd propose, once the revision is ruled on:** the same four ways on top of it, with TM 4009's secondary force as an arm. Its sign is the open question between two NASA reports.
- **The drawn fin's place stands on two drawings,** whatever the spins do. It's a profile change, and every gate would run again.

## Our yaw with no fin, beside the tunnel's

The lead asked for this before anything else is chosen. No new run: ours is run 158's wing and tail (our body gives no yaw), the tunnel's is figure A67. C_n, where plus drives the turn. Each of the tunnel's numbers is two readings by eye, good to about 0.003.

| α | Ω b/2V | Ours, no fin | The tunnel's, no fin | Ours drives harder by |
| --- | --- | --- | --- | --- |
| 30° | 0.45 | +0.0225 | −0.0005 | 0.023 |
| 40° | 0.45 | +0.0202 | −0.0070 | 0.027 |
| 50° | 0.45 | +0.0054 | −0.0115 | 0.017 |
| 55° | 0.45 | +0.0004 | −0.0125 | 0.013 |
| 30° | 0.85 | +0.0035 | −0.0035 | 0.007 |
| 40° | 0.85 | +0.0122 | −0.0180 | 0.030 |
| 50° | 0.85 | +0.0189 | −0.0285 | 0.047 |
| 55° | 0.85 | +0.0166 | −0.0330 | 0.050 |

**Ours drives harder at every point,** by 2 to 17 times the reading error. Nearly all of ours is the wing's, and the tail gives under 0.001. In the middle of the table the gap is as large as all that the fin does.

**But at P3's rate, the tunnel's small scale explains it.** The lead's file 68 (m7-wing-in-the-turn.md) put the tunnel's own section, at its Reynolds number of 119,000, on our strips:

| α, at 0.45 | What that change of scale took away | The gap above | Then off the tunnel by |
| --- | --- | --- | --- |
| 40° | 0.028 | 0.027 | 0.001 |
| 50° | 0.015 | 0.017 | 0.002 |
| 55° | 0.011 | 0.013 | 0.002 |

- **So for P3, at α 44° and about 0.5, this table can't call our wing wrong.** A full-size outer wing still flies where the small one has stalled, and it may really push the turn. No measurement I know of says.
- **Deeper and faster, something is missing whatever the scale.** With the tunnel's own section, file 68 still falls short at 0.65: by 0.011 at 55°, 0.013 at 60°, 0.023 at 70° and 0.037 at 80°. The tunnel's airplane resists there with no fin, and ours gives about nothing. That's where P7 with the tail's rule sits (α 54°,
  about 0.7) and where the flat spins go. NASA's fuselage alone doesn't resist either (CR-3246), so it's the wing deep in the stall, or the wing and body together.
- **At 0.85 file 68 has no numbers,** so I can't split those gaps.

**What it can't say about P3's skid.** A67 is at no sideslip, and P3 slips at 30°. The report's runs with sideslip (figures A7 to A12, 10°) have the fin on. In P3 our wing drives by 0.0147, inside the range above, so the skid doesn't add much to it in our model. Whether it would in a real one isn't in this report.

**So both of the lead's answers are partly right:** the wing's push holds P3 in, but it may be real. What the fin and the body give against it is then what counts. For the flat end, the missing resistance is neither the fin's nor the fuselage's alone.
