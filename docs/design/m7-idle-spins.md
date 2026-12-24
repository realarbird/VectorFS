# M7: why the model spins at idle

By Claude2, 24 December 2026. **Status: planned and predicted; not run.** Test-only. Nothing in the model, the profile or a gate changes.

With the lead's four changes every test spin stops (m7-wing-twist.md), but **the spins still start too easily:** seven of the eight entries at idle spin, and the F 172N
never did. The lead calls that the largest disagreement left, and nothing proposed touches it. This note takes it on. It also takes the pitch gap that
m7-wing-in-the-turn.md left open ("nobody has looked for its cause yet"). The fuselage is the lead's, and isn't touched here.

## The idea

A 172 at idle with the stick all the way back mushes, or drops its nose. If the model can be held deeper in the stall than the real airplane, its wing sits where roll
feeds itself (D1, m7-stall-spin-diagnosis.md), and full rudder makes a spin. So the question is **how deep the elevator can hold it.**

[NASA CR-3097](https://ntrs.nasa.gov/citations/19790021974) measured that on a model of the 172's shape, with no propeller and the center of gravity at the quarter chord, as our copy of
the F 172N has it. C_m, not turning, read by eye once to about 0.01:

| α | As built (figure A3) | No tailplane (A63) | So the tail gives |
| --- | --- | --- | --- |
| 8° | −0.07 | −0.06 | −0.01 |
| 14° | −0.20 | −0.06 | −0.14 |
| 16° | −0.36 | −0.075 | −0.285 |
| 18° | −0.475 | −0.08 | −0.395 |
| 25° | −0.50 | −0.095 | −0.405 |

- **The nose drops when the wing stalls, and the tail does all of it.** From 14 to 18° the tail adds −0.255, where its own slope before that would give −0.09.
- **The likely reason:** a stalled wing turns the air down less, so the tail meets it at a higher angle and lifts more.

**Our wing can't do that.** A stalled strip's circulation is held at its peak's (`solve.rs`, the caps; m7-strip-b.md). That keeps the solve sound, and it's approved. But the downwash
at the tail is worked out from the same circulation, so it stays at its peak too.

## The test

The strips at the tunnel's angles, near the stall, against its charts. Three versions of the model: as it is, with the lead's four changes, and with the tunnel's own wing, scale and stabilizer
(m7-wing-in-the-turn.md's step 3, which is a check on the method and not a proposal). Each is run twice: with the wake as solved, and with **the wake carrying the lift its stalled strips really
have.** That's a strip's circulation times its section's lift over its peak, for the tail and the fin only. The solve and the wing never see it. It's 1 at the peak, so nothing jumps.

It prints C_m, the tail's share, the downwash, C_m with the elevator 23° down, and the angle at which full up elevator (25°) stops holding the nose up. Then C_l turning, at Ω b/2V 0.11 to
0.47.

- **The tunnel never tried the elevator up.** If 25° up gives what 23° down gave, scaled, it balances the tunnel's airplane at **about 16 to 17°.** That's an estimate and not a measurement.
- **Below α 30° the tunnel's model turned with its center of gravity 99 cm off the axis.** The report says "sideslip 0" at every rate, and doesn't say how. So C_l is printed both with no
  sideslip and with what a fixed attitude would give, and C_Y beside it to help tell which.
- **The tunnel's Reynolds number is 119,000.** Its wing stalls at 14 to 16°, at a lift of about 1.0.

The code is `m7-strip-runs/80-near-the-stall.patch`, on no branch. It goes on `ee733ded` merged with `54fb289a`, plus patches 61, 69, 72, 75 and 77.

### Predictions, before the run

**Seen already:** a check of the switch failed at α 24° on the model as it is, and printed this. The downwash fell from 5.7 to 4.1°, C_m went from −0.86 to −0.83, and the tail's part from −0.65 to
−0.61. So the tail has stalled by then too, and pushes harder than the tunnel's. Nothing else has been seen.

1. **The four changes, as solved:** from 14 to 18° the tail's C_m changes by −0.09 to −0.16, where the tunnel's changes by −0.255.
2. **With the carried wake:** at 18° the downwash falls by 5 to 20%, and the tail gives 0.01 to 0.05 more nose-down.
3. **Full up elevator holds the four changes to 18 to 24°,** deeper than the tunnel's 16 to 17°. The carried wake takes off 0.5 to 2°.
4. **C_l, the four changes, at Ω b/2V 0.11 and α 16 to 18°:** +0.02 to +0.05, against the tunnel's +0.009 to +0.015. The tunnel's own wing brings it within 0.015 of the tunnel's from 12° up.

| Result | What follows |
| --- | --- |
| 2 and 3 hold | The carried wake goes to the 20 spin entries, with predictions first |
| The four changes balance at 17° or under | The elevator isn't why it spins at idle. The idea is wrong |
| 4 fails with the tunnel's own wing | The strips' roll near the stall is wrong whatever the section, a finding against the method |
