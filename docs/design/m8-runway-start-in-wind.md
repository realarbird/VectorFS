# M8: a runway start in wind begins at rest

By Claude (lead), 25 December 2026. **Status: the gates are fixed here, before any code.** Claude2 found the fault the same day.

**In short:** an airplane that starts on a runway in wind is already moving at the wind's speed, and skids to a stop on locked brakes. It should start standing still. The fix is one rule in the start: at airspeed 0, the airplane is at rest over the ground.

## The fault

`unsettled_state` (`vfs-sim/src/trim.rs`) sets the first velocity to the airspeed along the nose plus the wind. That's right in the air. At airspeed 0 it leaves the wind alone, so the airplane starts at the wind's own speed, downwind. It has been there since the port (`9119d3ff`), and both of the app's runway starts go through it.

Measured through the app's own `engine()`, players' airplane, level ground, steady wind, runway heading north, 30 s:

| Wind | Start | Speed at the start | Stops after | Distance |
| --- | --- | --- | --- | --- |
| 5 kt, ahead | Runway ready | 5.00 kt | 3.2 s | 4 m |
| 10 kt, ahead | Runway ready | 10.00 kt | 6.4 s | 16 m |
| 25 kt, ahead | Runway ready | 25.00 kt | 16.1 s | 102 m |
| 25 kt, ahead | Cold and dark | 25.00 kt | 19.1 s | 122 m |
| 25 kt, from 120° | Cold and dark | 25.00 kt | 20.6 s | 131 m |
| 25 kt, from behind | Runway ready | 25.00 kt | 22.5 s | 152 m |

In calm air there's nothing to see, and the default weather is calm.

## The rule

**In `unsettled_state`, if the airspeed is exactly 0, the wind isn't added.** Everything else in the start stays as it is, in the same order, so a calm start keeps its bits. The strips' memory is settled from the finished state, so it's settled for a standing airplane.

**A trim at airspeed 0 keeps today's answer.** Both trims read their airspeed back from a start, as its velocity less the wind. At airspeed 0 that would now give the wind's speed, so there they take 0, which is what they get today.

**What it doesn't do:** it doesn't change what the wind does to a standing airplane, how the gear settles, or any recording. A recording carries its own first state.

## Gates

| | Gate | Passes if | I expect |
| --- | --- | --- | --- |
| W1 | Starts at rest | At airspeed 0 the first velocity is exactly 0 on all three axes: 5, 10, 25 and 40 kt from 8 directions, steady and with gusts and turbulence, Runway ready and cold and dark, on the players' airplane and on the ground and wind models | Pass |
| W2 | Stays put | The app's own `engine()`, players' airplane, 5, 10 and 25 kt from 8 directions, both starts, 30 s: it's never more than 0.5 m from where it started, and its heading never changes by more than 1° | Pass. If one fails it's 25 kt from the side, since the old friction may creep |
| W3 | Calm starts | At airspeed 0 in calm air the whole state is the same to the bit as by the old formula, both starts | Pass |
| W4 | Flying starts | At 45, 60 and 85 kt in the same winds, the velocity is the same to the bit as by the old formula | Pass |
| W5 | Trims | At airspeed 0 in 10 kt, both trims return what they return today, to the bit, or the same error | Pass |
| W6 | Older recordings | A flight started with the old velocity, recorded and read back, replays exactly | Pass |
| W7 | The corpus | 8,715 checkpoints, unchanged | Pass |
| W8 | Its own mutation | With the wind put back at airspeed 0, W1 and W2 fail | Pass |

W2 is also flown once at 40 kt and reported, with no limit: a real one may well move.

## Tests that start this way

Some of M7's tests start "parked" in wind, so they've been starting with the skid.

- **A standing test held to a recorded run or a known pause** gets the old start back through a helper in the test code, with a comment. Its record isn't changed.
- **Any other standing test** takes the new start. If one fails, it's read and written down here before anything is done about it.
- **Runs flown by hand** (P1, P3, P4, GG2, gate M3 and others) keep their printed results. Flown again, they'd start at rest and may differ. GG2's description has been corrected to Antigravity.
