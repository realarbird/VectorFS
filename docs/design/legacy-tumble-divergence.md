# Finding: the legacy model diverges in a tumble

**Status: a finding, accepted by the lead as written (14 December, 01:02 UTC).** It changes
no model code, and nothing is proposed yet. Beyond the docs it adds one ignored test, the
reproduction (below, "The reproduction").
- B's envelope exploration found it (m7-strip-b.md, section 3, "The envelope"). That flew the
  legacy model through spins to learn which states the strip evaluator must handle.
- The lead asked for it as its own finding (13 December, 20:53 UTC): the inputs, the time to
  the error, and what the app does when `step()` returns it.
- Every number below comes from exploration runs in a throwaway worktree, never committed
  (listed at the end).

## 1. The inputs

- **The aircraft:** the trainer, as the app flies it. The legacy model, or `--m7-ground`,
  which replaces only the ground contact (`strips: None`), so the aerodynamics are the same.
- **The start:** trimmed with the engine running (`SystemsInitialCondition::Running`, as the
  app starts):
  - 60 kt, 3,000 m MSL, heading 0, a level flight path;
  - 40° N, 75° W, standard weather, no wind, turbulence seed 1;
  - flat analytic terrain at −5,000 m, so the ground is out of reach.
- **The controls,** from t = 0 and held: elevator +1, rudder +1, aileron +1 (with the rudder),
  throttle 0, flaps 0. The rest are as trimmed.
- **Stepped** at 120 Hz through `SimulationEngine::step()`, as the app steps it.

## 2. What happens

**`step()` returns `Err(SimError::NonFinite("forces"))`,** "non-finite model output: forces",
at 37.567 s, tick 4,509. Stepping the same state with `dynamics::advance`, the exploration's
first path, gave 37.57 s.

**The flight:**
- **0 to 17 s,** a spin: α 21° to 36°, |β| up to 39°, |ω| 0.5 to 3.7 rad/s, true airspeed 31
  to 52 m/s.
- **17 to 20 s,** it departs into a tumble. α swings through 147°. Sampled each second after
  that, it stays between 64° and 127°.
- **20 to 36 s,** the airspeed falls from 46 to 2.8 m/s while |ω| climbs from 6 to 78 rad/s,
  so Ω̂ = |ω| b / 2V goes from 0.7 to 150. It loses only 235 m.
- **36 to 37.5 s,** |ω| climbs from 78 to 460 rad/s.
- **The last three ticks:** |ω| goes from 780 to 1,990, to 1.4 × 10⁷, and to 5.4 × 10⁶⁴ rad/s.
  Then the forces aren't finite.

**It's sensitive to rounding.**
- An instrumented build (section 3) reordered some additions. On it, the same inputs failed at
  41.36 s instead.
- On that build the mirrored inputs (aileron −1, rudder −1) failed too, at 40.50 s. On the
  unmodified build they tumbled until they hit the ground, which pauses the flight.
- So the time is chaotic, but the divergence isn't an accident of one trajectory.

**Not every spin diverges.** In B's exploration:
- With power, or with the aileron neutral or against the spin, the spins stayed bounded
  (Ω̂ 0.02 to 0.36), and so did the inverted spins (Ω̂ to 0.37).
- Idle with the aileron with the spin tumbles:
  - flaps 30° reached Ω̂ 21 without failing in 40 s;
  - flaps 0 is the case above, in one direction, and hit the ground at Ω̂ 206 in the other.

## 3. Where the energy comes from

**The model makes energy.** Take the mechanical energy, ½ m v² + ½ ωᵀ I ω + m g h. Here m is
1,157 kg (empty, payload and fuel). I is the empty inertia, close enough for this, since fuel
adds little.
- It falls from 3.47 × 10⁷ J at 1 s to 2.49 × 10⁷ J at 30 s, as drag should make it.
- Then it rises: 2.58 × 10⁷ J at 34 s, 3.19 × 10⁷ J at 36 s, and 3.0 × 10⁸ J at 37.5 s.
- Nearly all of the rise is rotation, and only about 50 m of height is lost after 30 s. So the
  aerodynamic forces are doing positive work.

**The fin puts it in.** An instrumented copy of `evaluate_forces` split the power by term:
- each surface's force dotted with that point's velocity through the air, v + ω × r;
- each pure moment dotted with ω.

The wing, tail, body and thrust take energy out throughout. The fin's power is positive from
28 s on, and grows:

| t | 28 s | 30 s | 32 s | 34 s | 36 s |
|---|---|---|---|---|---|
| \|ω\| (rad/s) | 15.5 | 19.3 | 25.0 | 36.6 | 77.7 |
| the fin's power (W) | +2.1 × 10⁴ | +9.9 × 10⁴ | +4.2 × 10⁵ | +1.2 × 10⁶ | +1.5 × 10⁷ |

By 37.5 s it's 1 to 3 × 10⁹ W, in most ticks more than the wing and tail together take out.
The instrumented trajectory matches the unmodified one to four figures through 36 s.

**Why the fin, reading the code** (`aerodynamics.rs`, the fin's branch of the surface loop).
The exploration didn't separate the terms below, so this is a reading, not a measurement.
- The fin's force is always (−drag, f_y, 0) in body axes: drag along body −x and side force
  along body y, whatever the direction of the flow at the fin.
- Its angle is b = atan2(local_y, |local_xz|) + 0.65 × rudder. With the rudder at +1, that's
  0.65 rad of sideslip even with no sideways flow, and q is the full local dynamic pressure.
- In a tumble, the flow at the fin is mostly the rotation's own, ω × r. So the rudder makes a
  side force that grows like |ω r|², and its power has no reason to be negative.
- The drag along −x also does positive work whenever the fin moves backward through the air.
- A moment that grows like ω², acting on a fixed inertia, drives ω faster than exponentially.
  The run's |ω| accelerates that way.

**The last ticks are numerical.** At several hundred rad/s, the fixed 120 Hz step turns 4 to 6
radians a tick, and the state blows up within three ticks. That's the end of a divergence the
model had already started, not its cause.

## 4. What the app does today

1. `SimulationEngine::step()` returns the error from the force check at the end of
   `evaluate_forces`.
2. In `flight.rs`, `tick` passes it on with `?`, and so does `fly`. The simulation thread ends
   and stores "non-finite model output: forces" as the flight's failure.
3. The window's next frame reads the failure and bails with "simulation stopped: non-finite
   model output: forces" (`main.rs`, `frame`).
4. `fail` logs the error and exits the event loop, and `main` returns the error.

So **the app closes**, with the error logged and returned from `main`. It doesn't pause, and
there's no crash report, because nothing panics.

## 5. Why it matters for M7

- B's envelope (m7-strip-b.md, section 3) took its reachable states from these spins. The
  tumbles are where its Ω̂ of 21 and 206 come from.
- The strip evaluator doesn't use the legacy fin's force law. Whether an M7 flight can tumble
  like this is for its own validation, with its own aerodynamics.

## 6. What's not proposed

- No fix here, and no change to the legacy model, whose bits are frozen without a decision from
  the lead and the user.
- For that decision, the two places this touches are the fin's force law and what the app does
  with a non-finite step. Today that's closing the app; the alternative is pausing with the
  reason, as step 6 does for the M7 ground.

## The exploration, disclosed

- **Where it ran:** the throwaway worktree of B's exploration, detached at `4a7e572`. Nothing
  from it is committed, and its outputs stay in scratch.
- **The runs:**
  - `tests/explore_spin.rs`, `explore_legacy_spins` (B's note): the spins through
    `dynamics::advance`, with the trim from `trim_aircraft`;
  - `tests/explore_diverge.rs`, `explore_legacy_divergence_through_the_engine`: the inputs of
    section 1 through `SimulationEngine::step()`, a trace every second and every tick from
    37 s, the energy, and four variations (the mirror, flaps 30°, the aileron neutral, full
    power);
  - the same run, with `aerodynamics.rs` instrumented to record each evaluation's power by
    term, for section 3's table. That build reorders some additions, which is why its times
    differ after 36 s.
- **Run** with `cargo test --release -p vfs-sim --test <name> -- --ignored --nocapture`.
- **The reproduction is now in the tree** (next section). The exploration's runs still aren't.

## The reproduction

`crates/vfs-sim/tests/legacy_tumble.rs`, `the_legacy_model_diverges_in_a_tumble_within_60_s`,
test-only and `#[ignore]`d.
- It flies section 1's inputs through `SimulationEngine::step()` for at most 60 s at 120 Hz.
- It passes when `step()` returns `SimError::NonFinite("forces")` within that time, with no
  crash or pause before it. It fails if the flight crashes or pauses first, or if 60 s pass
  without the error.
- It prints the time and the tick. On the unmodified build that's 37.567 s, tick 4,509
  (section 2). That's sensitive to rounding, so the test doesn't pin it.
- It fixes nothing, and it passes while the divergence is there. It gives the user's decision
  a test to run: a change that stops the divergence makes it fail.
- **Run** with `cargo test --release -p vfs-sim --test legacy_tumble -- --ignored --nocapture`.

## The lead's review (14 December, 01:02 UTC)

- Accepted as written. The reproduction is committed, ignored and test-only, with this
  pointer.
- The lead takes the app side, in m8-stopped-flight.md (the note at `e1e0a7b`, its code at
  `024c1f8`, both in review). After a failed tick the simulation thread stops, and it keeps
  answering Freeze and Record. The window stays open, titled "Stopped: <failure>", instead
  of closing. That changes no physics bits.
- The fin's force law stays frozen, and the user decides it.
