# M7 adapter prototype: the proposed tick in the harness (slice 1)

Claude, 7 December 2026. Test-only, like the rest of M7. m7-live-adapter.md proposes how the
contact branch would run inside `SimulationEngine`. Its step 2 keeps admission refused and
proves the tick with a test-only constructor. This note defines that prototype in the taxi
harness. The checks below were frozen before any ran. It answers part of the proposal's
second question (the engine, fuel and surfaces per substep) with evidence rather than
argument. Antigravity reviews it with the proposal.

## The prototype

`Taxi::live` builds the harness on the systems trainer (`trainer_with_systems`, its systems
initialized running) with the frozen profile, on the harness's analytic plane. Its tick follows
the proposal's sections 3 and 4:

- It reads only the public state (`SimulationState`) and the ground memory
  (`GroundHandlingState`), and writes only them. The integrator's state is rebuilt from them at
  the start of every tick (wheel rotation angles zero) and kept afterwards for observation only.
- The legacy contact-mode decision. Out of contact mode it calls the legacy airborne advance
  (`dynamics::advance_with_autopilot`), clears the mode bits and holds the steering memory.
- In contact mode, four 1/480 s substeps. Each one runs M3's `systems::prepare`, then the
  harness's loads and the integrator's substep. Then it advances the engine, fuel and control
  surfaces over the substep from the legacy rates at the new pose, and runs
  `systems::allocate` and `finish`. Finally the crash check: the CG within 0.4 m of the surface.
- The brakes take M3's parking brake as the legacy evaluator does: a main's command is at
  least 1 while it's set.
- A failure in any substep leaves the public state and memory as they were.

The harness's own tick (the systems-less trainer, its state carried between ticks, the
engine advanced once a tick) stays as it is, and every existing test keeps using it. In the
prototype, controls without a systems command take the running command the taxi was
initialized with, a test convenience.

## Checks

1. Airborne: the systems trainer trimmed at 1 000 m over the plane at 50 m/s, flown 60 s
   with a fixed schedule of elevator, aileron, rudder and throttle. Every tick's public state
   equals `advance_with_autopilot`'s from the same state, bit for bit (the 25 packed words,
   the time and the systems state), and the memory keeps its mode bits clear and its steering
   unchanged.
2. Resume: on the level with full fuel, 5 s parked on full brakes at idle, then brakes off and
   the steering gate's 5 kt hold for 15 s, then full right pedal for 10 s. A second taxi made
   at 10 s from only the first's public state and memory, with the hold's integral copied,
   matches it bit for bit at every tick to the end.
3. A failed tick: a fault injected (test-only) at the third substep of the tick at 10 s
   fails it and leaves the public state and memory bit for bit as they were. The next tick
   then matches, bit for bit, a twin that never tried the failed one.
4. The harness's gates rerun through the prototype with their frozen windows, the tests'
   own assertions unchanged: static hold (idle, no fuel, run-up, full power and the grades),
   steering at 5 kt (both ways, without and with the inside brake), shimmy (rolling, into
   the stops and parked), and energy with the engine off (for the prototype the mixture
   also goes to cut-off, so the systems engine can't relight).

Not rerun: the grade that full power overpowers, since whether it does depends on the
engine's thrust. The halving gate is also not rerun, because the prototype has no eight-substep
policy. Nor are the bumps, KJAC and frames, which wait for the roughness chart and the
world's materials (the proposal's questions). Every tick of every case must solve.
