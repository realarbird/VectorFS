# M8: a runway start begins as the airplane stands

By Claude2, 26 December 2026, asked for by the lead. **Status: the cause and the rule are written. Run A, which only measures today's starts, comes next, and the gates' limits are set from it before any code. It isn't reviewed.**

**In short:** every runway start puts the airplane level, with no weight on its wheels. So in the first moment the nose falls by about 5½° and then settles at about 4° nose-down. Every player sees it. **The fix is to work out how the airplane stands and to start it there.**

It's the item that m8-runway-start-in-wind.md leaves open. That note's rule comes first: at airspeed 0 a start is at rest.

## The cause, by reading

`parked_at` in vfs-app's `flight.rs` makes the start. Three things are off in it:

1. **The airplane is level.** On its wheels it stands about 3.9° nose-down, because its mains reach 0.13 m lower than its nose wheel (m7-parked-attitude.md).
2. **No strut is pressed in.** They carry the weight only once the airplane has sunk by about 5 cm on the mains and 3 cm on the nose.
3. **The wheels hang 19 mm over the ground at full fuel.** Their reach is measured from the airplane's datum, but the start's height is its CG's, and the fuel puts the CG 19 mm below the datum. It was meant to say "just touching".

## The rule

**The height and the pitch at which the three struts carry the weight,** worked out and not flown:

- **The loads** come from where the CG's weight falls between the nose wheel and the mains, with the airplane pitched as it will stand.
- **Each strut sinks by its load over its stiffness.** Both ground models use the same spring, so one answer serves both.
- **The pitch and the height** are those at which each wheel is that far into the ground under it. The ground is read under each wheel, so a runway's slope along its length is in it.
- **It's solved by a few steps of Newton's method,** since the pitch moves the loads a little. It takes about a dozen steps of arithmetic and three looks at the ground each. It should take microseconds.

**It follows the airplane's own numbers:** the gear's positions, radii and stiffness, the CG and the fuel. If the nose leg is ever lengthened, the start follows by itself.

**A check already made, by hand:** for the players' airplane it gives −3.884° at full fuel, and run 193 measured −3.88°.

**Where it goes:**

- **A function in `vfs-sim/src/trim.rs`,** beside `create_state`, that gives the height and the pitch for a place, a heading and a fuel. `parked_at` uses it for its answer.
- **The pitch travels in the start's `flight_path`.** `create_state` already pitches the airplane by it, and at airspeed 0 there's no path for it to mean anything else. So no state, no recording and no other caller changes. A field of its own would be cleaner, and touches every place that writes a start out in full. **I'd take the first, and it's the lead's to say.**
- **Where the ground can't be read under a wheel,** the start is as today.

**What it leaves out,** each small, and measured below:

- **The engine's pull at idle:** about 130 N, which lowers the nose by about 0.07° by hand. `parked_at` doesn't know whether the engine will run.
- **M7's bumps:** a few millimeters under each wheel, which only M7's ground sees.
- **The wind,** and a slope across the runway. A runway's ground is level across. On an apron that isn't, the airplane would still roll onto its low wheel.
- **The old friction's rocking at idle,** 0.16° in all, which isn't the start's.

## Run A: how far is the formula from where the airplane settles? (written before it's run)

**Today's start, as the app makes it,** at all the built-in runways, for the players' airplane and M7's ground and wind, cold and dark and at idle, in calm air. It's flown for 15 s. It reads how far the nose and the CG move in the first 2 s, where they are between 10 and 15 s, and the ground's height under each wheel. It's `tests/runway_standing.rs`.

**The formula is worked out beside it** by `m8-runs/runway-attitude-check.py`, from the airplane's numbers and those heights only. No game code is written for this.

**Predictions:**

1. **Players', cold and dark:** within 0.02° and 1 mm of the formula, at every runway.
2. **Players', at idle:** 0.07 to 0.2° lower than the formula, rocking by 0.08° each way.
3. **M7's, cold and dark:** within 0.3° at every runway, and spread by 0.1° or less, by its bumps. At idle the same, a little lower.
4. **Today's nose drop is 5 to 6° in every row,** and the CG falls by 8 to 13 cm.

**How the limits follow:** the gates' limit on pitch has to be over what the formula leaves out, which is prediction 2's and 3's largest, and far under today's drop. If run A puts that over 0.5°, the formula is wrong or leaves out too much, and it comes back here before any gate is written.
