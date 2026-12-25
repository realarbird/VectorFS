# M7: the turning fuselage

The lead, 23 December 2026. **Status: the method failed its blind test and isn't used.** The prediction was committed first (`e7be89dc`), then
NASA's charts were opened. No code in the crates.

**In short: NASA's fuselage alone neither resists the turn nor drives it.** Ours gives no yaw either, so it isn't what's missing. The same report shows what is: **past the stall, our wing pushes the
turn along where NASA's resists it.** That corrects m7-spins-let-go.md.

The model's fuselage is one drag force at one point. It doesn't resist being turned. I took that for the largest thing missing in the spins (m7-spins-let-go.md), and the revised drag was to wait for
it. This note looks for the force and tests it. Everything up to "The result" stands as it was committed before the test.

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

## The result

CR-3246's figures A31 to A36, 8, 9 and 10, and its discussion. Read by eye, once. The body's own points scatter by about 0.005, and by up to 0.014 when it isn't turning.

| Prediction | Measured | Held? |
| --- | --- | --- |
| 1. At Ω b/2V 0.2 and α 60 to 90°, C_n +0.003 to +0.012 | −0.009 at 60°, and 0 to +0.004 from 70 to 90°, inside the scatter | **No** |
| 2. It changes to resisting between 0.3 and 0.6 | It stays within 0.007 of zero to 0.9 | **No** |
| 3. At 0.9 and α 70°, −0.020 to −0.045 | −0.003 | **No** |
| 4. At 0.9, C_n at α 50° is 0.4 to 0.7 of that at 90° | −0.011 at 50°, and about −0.003 at 90°: the other way round | **No** |
| 5. Not turning at α 90°, C_N 0.10 to 0.20 | 0.38 | **No** |

The report says it in words: the body "generates virtually no yawing moment at any angle of attack or rotation rate". So the table's last row applies: **the method isn't used, and the measured body is
what's left. It gives no yaw, as ours doesn't.**

- **Why it failed, as far as I can tell:** prediction 5 fails with no turn at all, by a factor of two. So the section isn't like this body. Its bottom corners are sharp, and the flow
  leaves them at any angle. I haven't tested that.
- **What it doesn't show:** a full-scale fuselage, at ten times the Reynolds number, could still resist. Nothing I've found measures one, so nothing is proposed.

## What does resist the turn

The report adds the parts one at a time. C_n at Ω b/2V 0.6, read from figure 8 to about 0.003:

| α | Body | With the wing | With the wing and the fin | The whole airplane |
| --- | --- | --- | --- | --- |
| 50° | −0.003 | −0.017 | −0.043 | −0.018 |
| 60° | 0.000 | −0.019 | −0.051 | −0.016 |
| 80° | +0.005 | −0.011 | −0.047 | −0.012 |

- **The wing resists,** by about 0.015 to 0.02.
- **The fin resists by about 0.03,** and the low horizontal tail takes nearly all of that away.

**Ours, beside CR-3097's airplane with its fin off** (`64-rotary-balance-let-go.txt`, the new drag, at Ω b/2V 0.65):

| α | Our wing | All of ours, no fin | The tunnel's, no fin |
| --- | --- | --- | --- |
| 40° | +0.029 | +0.030 | −0.010 |
| 50° | +0.022 | +0.022 | −0.018 |
| 60° | +0.010 | +0.010 | −0.024 |

**So the gap of 0.03 to 0.04 is the wing's.** Two airplanes in the tunnel agree on the sign, and ours has the other one.

**The likely reason** is the force along the wing's chord. The report says that force makes the wing's yaw, and its figure 9 measures it, not turning: aft, at +0.04 to +0.06, from 16 to 35°. Ours pulls forward by 0.28 at
20.5°, and by up to 0.26 to 25° as it is. In the spin the outer wing works at just these angles, and a pull there drives the turn.

**One caution, and it matters:** figure 9 is at a Reynolds number of 128,000, where a wing stalls early, near 12°. Ours is a full-scale section, which keeps its pull longer. So part of this gap can be the tunnel's scale and not our error. The
next step is to find which strips make the drive, and what full-scale measurements say at their angles.
