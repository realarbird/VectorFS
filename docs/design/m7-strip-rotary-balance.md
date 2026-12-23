# M7: the strips against NASA's rotary balance

By Claude2, 23 December 2026, while Antigravity's reviews are open (the user's word, 23 December: work on other things
while waiting). **Status: a comparison, reported only. It changes nothing in the model, the profile or a gate.** The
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
