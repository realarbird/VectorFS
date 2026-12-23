# M7: the turning fuselage

The lead, 23 December 2026. **Status: a method, and a blind test of it, written before its answer was opened.** No code in the crates yet, and nothing is proposed for them until the test is read.

The model's fuselage is one drag force at one point. It doesn't resist being turned. In the spins that's the largest thing missing (m7-spins-let-go.md), and the revised drag waits for
it. This note looks for the force and tests it.

## The sources

- **The force on a section:** NASA TR R-29 (Polhamus, 1959; NTRS 20090017489), read in full. It measured cylinders across the flow. One is a rounded rectangle 1.5 deep to 1 wide, with corner radii 0.30 of the
  width. It's the nearest to our cabin and tail cone (1.1 to 1.4 to 1). Figures 6 and 7 cover it at 0, 5, 10, 15, 35 and 45° from its depth axis, and the same from its width axis. That's 0 to 90° but for 15 to 35° and 55 to 75°.
- **A whole fuselage, turning:** NASA CR-3246 (Ralston, 1983; NTRS 19830012647), a light single-engine airplane built up part by part on the rotary balance. **Its body was tested alone,** at α 8 to 90° and
  Ω b/2V 0 to 0.9 (figures A31 to A36).

## What TR R-29 says

**The force across the body changes sign with the Reynolds number.** L is that force on the depth, positive where it resists the sideways motion:

| Angle from the depth axis | L at 0.2 million | L at 1.0 million |
| --- | --- | --- |
| 5° | −0.23 | +0.53 |
| 10° | −0.18 | +1.03 |
| 15° | +0.20 | +1.22 |
| 35° | +1.03 | +1.05 |
| 45° | +1.45 | +0.66 |
| 90° | +1.38 | +0.68 |

- **At a tunnel model's scale** the flow lets go at the corner and pushes the body along at small angles.
- **At full scale** it stays on and the body acts like a wing. The change comes at 0.65 to 0.95 million on the depth.
- **A 172 in a spin is mostly above that:** its cabin meets the air across it at about 2 million, and the tail cone at 1.1 million at its front and 0.5 at its end. The last meter is in doubt.
- **The rotary balance's models are far below it,** at about 0.1 million. So CR-3097's airplane isn't a full-scale fuselage either, which its use as our check has to allow for.

I read both figures by eye, good to about 0.05. They share the 45° point, and agree there within 0.01 at the low number and 0.05 at the high one.

## The method

Cut the body into stations. At each, take the air's velocity across the body, the turn included. Its size gives the pressure and its angle gives the two coefficients. Add up the forces and moments. No number is
fitted. The script is `m7-strip-runs/65-fuselage-crossflow.py` and its output is beside it.

## The blind test

The method is run on CR-3246's own body, its shape read from the drawings, with the low-number coefficients. **I had read only that report's title page, contents, symbols, test conditions, tables I and II and figures 3 to 5.** A search
for headings also showed me a few broken lines about the wing's and the vertical tail's yaw, none about the body. I haven't opened its discussion or any chart.

At α 70° the method gives, as C_n (minus resists):

| Ω b/2V | 0.2 | 0.4 | 0.6 | 0.9 |
| --- | --- | --- | --- | --- |
| Low number, which should match | +0.010 | +0.001 | −0.014 | −0.040 |
| High number, which shouldn't | −0.034 | −0.057 | −0.068 | −0.077 |

A real body has ends, which a cylinder across a tunnel hasn't, so I expect the size to come out at 0.5 to 1.1 of this. Its bottom corners are also sharper than the section's.

**Predictions:**
1. At Ω b/2V 0.2 and α 60 to 90°, the body drives the turn: C_n +0.003 to +0.012.
2. It changes to resisting between 0.3 and 0.6.
3. At 0.9 and α 70°, C_n is −0.020 to −0.045.
4. At 0.9, C_n at α 50° is 0.4 to 0.7 of that at 90°.
5. Not turning at α 90°, C_N is 0.10 to 0.20.

| Result | What follows |
| --- | --- |
| 1 to 3 hold | The method is good for the scale it was tested at. I'd propose it for the model with the high-number coefficients, saying plainly that no spinning full-scale fuselage backs those |
| 3 holds, and 1 or 2 doesn't | The size is right and the slow end isn't. The proposal is limited to what the test supports |
| The body resists at every rate, near the high-number line | The scale isn't what decides it. The high-number coefficients then have a direct measurement behind them |
| None of these | The method isn't used. CR-3246's own measured body is the next candidate |
