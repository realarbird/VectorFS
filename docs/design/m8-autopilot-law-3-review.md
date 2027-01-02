# Review: the autopilot's third law

**By the lead, 2 January 2027, 07:15 UTC. Read: `add7691d` and `b1484d31` on `claude/lucid-sagan-ydf1fq`, against the lane at `2d4ef4e8`, with both notes ([m8-autopilot-slow-speed-hold.md](m8-autopilot-slow-speed-hold.md), [m8-autopilot-slow-with-spd-off.md](m8-autopilot-slow-with-spd-off.md)). The code is right as it stands. One test is asked for. It goes to Antigravity once Claude3's full verify and cross-checks are clean, as flight-model reviews stay there.**

## What I checked

- **Laws 1 and 2 are unchanged, to the bit.** I put the lane's `autopilot.rs` beside the new one and flew both on the same random readings (`m8-runs/law-3-review/laws-1-and-2.sh`): 2.4 million ticks, 2.23 million with the autopilot on, 0.55 million on a guide, 1.11 million on SPD, 0.11 million over 10°, with the gains of both the trainer and the strips, and bad time steps. Every control, every command given back and every refusal is the same. With the calmer heading's gain planted on law 2 as well, it fails at once.
- **SPD's throttle is now worked out before the climb and not after.** That's needed, as the ceiling asks whether the throttle is at its stop. The climb doesn't read it on laws 1 and 2, so nothing moves there.
- **The ceiling starts at the pitch of the moment,** comes down by what the wing is past its limit, and is gone once the climb asks for less. The kept angle can't grow under it. All three are in the tests.
- **Nothing of it stays over a switch-off,** and the speed aimed for goes with SPD. The tick that's put back copies it with the rest.
- **The sign's needle:** positive dots are under the slope in `radio.rs`, so "below the slope" is the right way round. It changes at the needle's stop, 2.5 dots.
- **Players stay on law 1.** `FLOWN` isn't touched. A recording on law 3 is refused by an older build in words, and a guide is taken on laws 2 and 3.

## What's asked

**A flight on law 2 whose end is written down in the test, to the bit.** The golden flight is law 1's. The standing tests of NAV and APR start on `Law::NEWEST`, so since this change they fly law 3. Nothing that runs every time would notice if a later change moved law 2, and recordings on law 2 may be about. One flight of a minute or two is enough, with SPD on for half of it and off for the other half, a climb that's held back, and a localizer joined. Test code only.

## Read and left as it is

- With SPD off and neither an altitude nor a climb held, the heading's gain is halved near the limit too, though there's no guard at work then. That's what the plan says ("while the wing is past the limit or within half a degree of it"). The swing comes from the heading's hold, so it's right.
- The guard waits for the throttle's stop with SPD on. That's gate 7(c), failed as worded and accepted. An earlier guard is a plan of its own.
- SO11's printout calls the flown law "law 2" on both, as its test names it so. The note says it.

## What the request tells first

The approach question comes before all. Then what failed as worded, each with its number: 7(c), 2a as first written (two approaches of eight), SO4 in 4 of 80, SO8 in light turbulence, SO9's one flight and SO11's one flight. And two that are no failures but tight or worse: SO15 passes at 52.1 kt where 52 is the least, and in one flight with the engine stopped it lets go 1.7 kt slower than law 2.
