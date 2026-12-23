# M7: the strips against NASA's rotary balance

By Claude2, 23 December 2026, while Antigravity's reviews are open (the user's word, 23 December: work on other things
while waiting). **Status: both runs done, not reviewed. Reported only: nothing in the model, the profile or a gate changes.** The
test is `strips/rotary.rs`.

## Why

The diagnosis (m7-stall-spin-diagnosis.md) found that six spins never stop. They go flat at α 70 to 79°, where the rudder
works backward. Nothing in it could say how a real one behaves there. I looked for a source on that, and found one that
covers much more.

## The source

**[NASA CR-3097](https://ntrs.nasa.gov/citations/19790021974)** (1979), "Rotary Balance Data for a Typical Single-Engine General
Aviation Design for an Angle-of-Attack Range of 8° to 90°. I: High-Wing Model B". A model was held at an angle of attack in Langley's
spin tunnel and turned about the wind, both ways, up to Ω b/2V 0.85. All six forces and moments were measured. It was also tested
with the rudder and elevator deflected, and with the fin or tailplane off.

**Its model B has the 172's shape.** The report doesn't name an airplane. At 1/6.5 scale (its figure 1), its table I gives:

| | Model B, full size | Our strips |
| --- | --- | --- |
| Span | 35.8 ft (10.9 m) | 11.0 m |
| Wing area | 174 ft² (16.2 m²) | 16.2 m² |
| Chords, root and tip | 1.63 and 1.13 m | the loft's |
| Section | NACA 2412 | NACA 2412 |
| **Wing incidence, root and tip** | **+1.5° and −1.5°** | **+2° at both** |
| Dihedral | 1.7° | the loft's |
| Tailplane incidence | −3.5° | −1.5° |
| Rudder travel | 25° each way | 16.2° each way |

Its drawing (figure 5) shows the strutless outline of a 172 with the swept fin, dorsal fin and wrap-around rear window.

**What limits it:**
- **It's small and slow:** Reynolds number 119,000 on the chord, against about 3 million in flight. The stall itself depends on that a
  lot. Past about 30°, where the flow has left the wing anyway, it should matter much less. That's a judgment, not a measurement.
- **No propeller,** and no struts that I can see.
- **I read its charts by eye,** once, to about half a small square: 0.002 in C_n, 0.002 to 0.005 in C_l, 0.01 in C_A, and 0.02 in C_N and
  C_m. The reads are in the test. The odd coefficients are half the difference between the two directions.
- **Below α 30° I've left it out.** There the model was turned with its center of gravity 99 cm off the axis, and I haven't worked out how the
  report defines its sideslip then. That's the range the wing drop needs, so it's worth doing next.

## What the charts say by themselves

**1. In a flat spin the rudder does almost nothing.** With 25° against the rotation, at Ω b/2V 0.45 to 0.85, C_n changes by:

| α | 30° | 40° | 50° | 55 to 90° |
| --- | --- | --- | --- | --- |
| Toward stopping it | +0.006 to +0.014 | +0.003 to +0.006 | 0 to +0.002 | −0.004 to +0.001 |

- **So the rudder fades out by about 50°.** Past that, what's left is about what I can read, and more of it is slightly the wrong way
  than the right way.
- **D6's reversed rudder is the same size,** −0.001 to −0.004 for 16.2°. So the reversal isn't shown to be a fault. **This changes what
  the diagnosis suggested**, that the rudder's reversal is the first thing to check.

**2. In a flat spin the airframe itself resists the turn, strongly.** At α 70° and Ω b/2V 0.85, C_n is −0.057, and −0.042 with the fin
off. That's many times what any rudder gives.

**3. D6's model does the opposite.** In its flat spins the wing pushes the turn along at 0.039 to 0.045, and only the fin holds it back,
by about as much. The two aren't at the same condition (D6's turned a little faster, and with sideslip), which is why the test below puts the
model at the report's own.

**4. The wing is twisted,** by 3° from root to tip. Our profile has none, because no source had one: "Gate 7's stall and
wing-drop evidence would show a need for washout, which then needs a source" (m7-strip-profile.md). The need is there now (finding A), and
this is a source for a model of this shape. A search result quotes Cessna's structural repair manual as giving 3°37' for the 172. I haven't
seen the manual, so that isn't checked.

## The comparison

The strips at the same α, turning about the wind through the wing's quarter chord at the same Ω b/2V. No propeller, no ground, surfaces neutral,
the downwash instant. α 30, 40, 50, 55, 60, 70, 80 and 90°.
- **Odd:** C_n, C_n without the fin, and C_l, at 0.45, 0.65 and 0.85.
- **Even:** C_N, C_A and C_m, at 0, 0.45 and 0.85.
- **The rudder,** full right in a left and a right spin.
- **The wing's section alone,** its chordwise force past the stall.

"Without the fin" is the model's total less its fin's. In the model the fin acts on nothing else, so that's the same as taking it off.

### Predictions, written before the run

I'd seen D6's output, the profile's method past the stall and the charts. Nothing has been evaluated at these conditions.

1. **C_n without the fin has the wrong sign** at α 50 to 80° and 0.85: +0.01 to +0.05, against the tunnel's −0.03 to −0.05.
2. **The whole C_n is too weak** at α 70° and 0.85: between −0.02 and +0.02, against −0.057.
3. **The cause is the wing's chordwise force.** The profile takes Viterna-Corrigan past the stall, which leaves the section a forward
   pull, (A2 − B2) cos²α, out to 90°. The forward-moving wing sees a lower angle and more speed, so it's pulled forward harder. The
   tunnel's airplane is pushed aft at 30 to 60°. Predicted at no rotation, α 30 to 40°: C_A −0.10 to −0.30, against +0.18.
4. **C_N is 30 to 60% too high** at α 70 to 90°, since the profile's plate drag is the two-dimensional 2.01 and the real wing's is
   nearer 1.2.
5. **C_l has the right sign** from 30 to 60° and is within a factor of 2.
6. **The rudder** falls to under a third of its α 30° value by 50°, and is slightly reversed from 70° on.

### What the answers would mean

| Result | What I'd propose for review |
| --- | --- |
| 1 and 3 as predicted | The chordwise force past the stall is the first thing to fix for the spins that don't stop, from a source, as a reviewed change to the profile. Not from these charts as a fit |
| 1 right, 3 wrong | The sign comes from somewhere else: the body element, which has no yaw damping, is next |
| 1 wrong | D6's flat spins differ from the tunnel's condition in some way I've missed. Nothing is proposed |
| 4 as predicted | The aspect-ratio limit on the plate's drag goes to review again (m7-strip-profile.md, "What has no source", item 4) |

**Whatever it says, this isn't a calibration target** for the air fit, and nothing here is fitted to it.

## The first run

Run once at `2bb620a3`; its output was committed unread (`docs/design/m7-strip-runs/56-rotary-balance.txt`). At Ω b/2V 0.85, the model and then
the tunnel:

| α | C_n | C_n, no fin | C_l | C_N | C_A, not turning |
| --- | --- | --- | --- | --- | --- |
| 30° | −0.007, −0.022 | +0.003, −0.004 | −0.130, −0.141 | 1.48, 1.69 | −0.22, +0.18 |
| 40° | **+0.012, −0.030** | +0.023, −0.018 | −0.075, −0.104 | 1.77, 1.89 | −0.15, +0.18 |
| 50° | **+0.025, −0.040** | +0.038, −0.029 | −0.057, −0.090 | 1.94, 1.95 | −0.09, +0.12 |
| 60° | **+0.020, −0.049** | +0.038, −0.037 | −0.060, −0.065 | 2.04, 2.07 | −0.03, +0.12 |
| 70° | **+0.008, −0.057** | +0.030, −0.042 | −0.048, −0.042 | 2.13, 2.08 | +0.02, +0.04 |
| 80° | −0.006, −0.060 | +0.021, −0.046 | −0.024, −0.014 | 2.18, 2.23 | +0.05, −0.06 |

**From α 40 to 70° the model's airplane drives its own spin, where the tunnel's resists it.** All of the drive is the wing's. The roll, the normal
force and most of the pitch are about right, so the fault is narrow.

### The predictions

| | Held? |
| --- | --- |
| 1. C_n without the fin has the wrong sign at 50 to 80° | **Yes:** +0.021 to +0.039 |
| 2. The whole C_n is too weak at 70° | **Yes:** +0.008 |
| 3. C_A is forward at 30 to 40° | **Yes:** −0.22 and −0.15 |
| 4. C_N is 30 to 60% too high at 70 to 90° | **Only when it isn't turning,** by 32 to 35%. At 0.85 it's within 6%. I didn't say which I meant |
| 5. C_l has the right sign and is within a factor of 2 | **The sign, yes. The size, no:** at 0.45 it's a sixth of the tunnel's at 30° and 2.04 times at 60° |
| 6. The rudder is under a third of its 30° value by 50°, and reversed from 70° | **The reversal, yes. The fade, no:** the model's rudder is already weak at 30° (+0.003 on average for 16.2°, against +0.011 for 25°) and jumps about there |

**So 4 doesn't argue for a lower plate drag.** That would fix the airplane that isn't turning and spoil the one that is.

## Why the wing is pulled forward

The profile starts Viterna-Corrigan at the last measured lift point, 20.5°. It needs the drag there too, and the source had none, so the drag was
estimated: Viterna-Corrigan again, from the drag at the greatest lift, 0.023 (m7-strip-step1.md, item 4; the profile calls these Estimated).

**[NACA TN 3361](https://ntrs.nasa.gov/citations/19930084501)** (1955) measured lift and drag of the NACA 0012 from 0 to 180° at
R 1.8 × 10⁶ in Langley's low-turbulence pressure tunnel. From its figures 1 and 3(b), by eye:

| α | c_l: 0012, our 2412 | c_d: 0012, our 2412 | Chordwise, positive aft: 0012, our 2412 |
| --- | --- | --- | --- |
| 20° | 0.69, 1.16 | **0.30, 0.11** | +0.05, −0.29 |
| 26° | 0.86, 1.15 | 0.46, 0.27 | +0.04, −0.26 |
| 32° | 1.01, 1.16 | 0.69, 0.45 | +0.05, −0.23 |
| 45° | 1.15, 1.14 | 1.17, 0.91 | +0.01, −0.16 |
| 60° | 0.98, 0.93 | 1.65, 1.44 | −0.02, −0.08 |

- **Once the section has stalled there's no forward pull left on the 0012.** Ours keeps a quarter of its dynamic pressure's worth, and loses it
  only slowly.
- **In a flat spin that lands where it does most harm.** At α 70° and Ω b/2V 0.85, the forward-moving tip is at about 30° locally with 1.7 times
  the dynamic pressure, and the other tip is past 90° with no pull at all.
- **The two sections differ.** Report 824's 2412 still lifts 1.14 at 20.5°, so it stalls more gently and may keep some pull there. By 26 to 45° both
  are fully stalled, and I'd expect them to be close. That's a judgment: I've found no 2412 measured there.
- The 0009's table, on the tail and fin, is made the same way.

## The second run

It tests whether that is the cause: the first run again with **only the wing's chordwise force changed**, to the 0012's from 26 to 90° and in a straight
line to it from 20.5°. The force normal to the chord and the moment stand. It's a test of the cause and not a proposed table.

### Predictions, written before the run

1. **The wing stops driving the spin:** its C_n at 0.85 is between −0.010 and +0.005 at α 50 to 70° (it was +0.030 to +0.039).
2. **The whole C_n turns to resist it** at 40 to 70° and 0.85, at −0.010 to −0.030.
3. **That's still short of the tunnel's** −0.030 to −0.057, by about half. The rest would be the fuselage, which in the model gives no yaw when it turns.
4. **C_A when not turning goes aft** at 30 to 40°, to between 0 and +0.08, still under the tunnel's +0.18.
5. **C_N and C_m change by under 3%,** and C_l by under 20%.

## The second run

Run once at `7300de65`; its output was committed unread (`docs/design/m7-strip-runs/57-rotary-balance-measured-chordwise.txt`). At Ω b/2V 0.85:

| α | The wing's C_n: as it is, changed | The whole C_n: as it is, changed, tunnel |
| --- | --- | --- |
| 30° | +0.003, +0.013 | −0.007, +0.003, −0.022 |
| 40° | +0.022, +0.019 | +0.012, +0.009, −0.030 |
| 50° | +0.037, +0.020 | +0.025, +0.008, −0.040 |
| 60° | +0.037, +0.011 | +0.020, −0.006, −0.049 |
| **70°** | **+0.030, +0.003** | **+0.008, −0.019, −0.057** |
| 80° | +0.021, +0.005 | −0.006, −0.022, −0.060 |

| Prediction | Held? |
| --- | --- |
| 1. The wing's C_n is −0.010 to +0.005 at 50 to 70° | **Only at 70°** |
| 2. The whole resists at 40 to 70°, by 0.010 to 0.030 | **Only at 70°.** At 60° it resists by 0.006; at 40 to 55° it still drives |
| 3. It's still short of the tunnel's, by about half | **Short, but by more:** two thirds at 70° and seven eighths at 60° |
| 4. C_A goes aft at 30 to 40° when not turning, 0 to +0.08 | **Yes:** +0.05 and +0.04 |
| 5. C_N and C_m change by under 3%, C_l by under 20% | **C_N and C_l, yes. C_m, no:** up to 20%, at 30°. The wing is above the reference point, which I'd forgotten |

### What the two runs show

**1. In a flat spin, the wing's drive is the estimated drag's doing.** At 70 to 80°, where D6's spins sit, using the 0012's chordwise force removes
three quarters or more of it at 0.85. That covers about two fifths of the gap to the tunnel at 70°.

**2. The larger part of the gap is something else, and the fuselage is the likely one.** With the change and without the fin, the model at 70° gives +0.003
and the tunnel −0.042. The model's body element gives no yaw at all when it turns. A real fuselage swung broadside through the air
resists it. The report's model without a fin still has its fuselage and tailplane, so I can't split the two from these charts.

**3. At 40 to 60° the change isn't enough, and the tunnel may not be a fair test there.** At 50° the forward-moving tip is at about 10° locally,
so it's flying, not stalled, and is pulled forward as any flying wing is. How much of the wing still flies depends on Reynolds number, and the
tunnel's was 25 times too low.

**4. Nothing here says the six spins would stop.** No flight was flown. A weaker drive should make a flat spin slower or steeper, but that's an expectation.

## What I'd propose, for review

Nothing is changed. Each of these needs the lead's plan, Antigravity's review and the usual reruns, and **they should be decided before the air
file is frozen**, since each changes the model that the fit is run on.

1. **The drag past the stall, from a measurement.** Replace the estimate between the greatest lift and 20.5°, and Viterna-Corrigan's start, with
   a source. TN 3361 is one for the 0012. Still to settle: whether it can stand for the 2412 between 16 and 26°, where the two stall differently. The wing
   drop (finding A) lives in that same range, so this may move it too.
2. **A yaw resistance for the turning fuselage,** from a source on fuselages turning broadside. I haven't looked for one yet. Not from these charts: they're
   the check, and fitting to them would use it up.
3. **The wing's twist.** 3° in model B, and 3°37' in a second-hand quote of Cessna's repair manual. Tips that stall last are the usual reason for it, so it bears on finding A.
4. **Not the rudder.** The tunnel's hardly works in a flat spin either.
