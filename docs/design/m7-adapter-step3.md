# M7 adapter step 3: recording v4 (scope, defined before code)

Claude, 8 December 2026. Step 3 is recording v4 and its replay gate (m7-live-adapter.md,
section 9; the gate is m7-replay-gate.md, revised for step 2b in `3171aa7`). The gate runs
through the engine's public API with the admitted installation, so it needs the engine to
carry an M7 state: validation that admits it, sensors and frames that can read it, and a pause
on a failed solve. The proposal put those in step 4. This note brings them forward behind the
guard, as already decided in m7-adapter-step2.md ("Answers recorded for step 4"), so the gate
can run. `live::admitted()` stays false in every build but the unit tests, so after step 3
production still refuses every flight model: lifting the guard stays step 4's decision, with
the factory and the app's selector.

## Behind the guard

1. **Admission in validation.** `checked_flight_model` accepts, while admitted, exactly the
   installation (proposal section 1): schema version 1, model `vectorfs-native-m7-ground-v1`,
   revision 1, a ground group that validates in full, three gears and M3 systems; and a state
   whose ground memory has one entry per gear in the gear's order and IDs, steering memory for
   the named gear, every number finite and in its limit, and a chart that is its own nearest
   node or absent. Anything else, and everything while not admitted, gets today's error. The
   two contract tests keep their meaning.
2. **The legacy views.** Every legacy call the engine makes for the installation (the systems'
   fuel flow, the sensors' air data) runs on the view with the flight model stripped from the
   aircraft and the state, as the contact branch's do.
3. **The sensors' force** (question 1's answer): the last accepted contact tick's mean force on
   the airframe, which the engine keeps beside the state; where there's none (after a reset, a
   replay's start, out of contact mode, before the first tick) the force at the accepted state
   without the tyres' reactions: the masked aerodynamic and propulsive force and the struts'
   support. `advance_observed` returns the mean with the substeps. Nothing else in the sensor
   frame changes.
4. **The pause on a failed solve** (question 4's answer): `step` returns `Ok` with a paused
   snapshot and `PauseReason::GroundSolveFailed { tick, substep, reason }`; the state, memory,
   tick count and pending input are the accepted tick's. Resuming retries the same tick.
5. **Frames.** The snapshot's `flight_model` is `FlightModelFrame { model_id, ground }`, the
   ground frame derived as `Taxi::observe` derives it (m7-frame-observations.md), at the
   accepted state with the tick's actual controls, its brake modes as the step 2 note answers.
   That derivation moves from the harness into `ground::live`; the harness calls it.

## Recording v4

6. **The header.** Version 4 and the installation's model ID when the aircraft is the
   installation; compatible only while admitted, with the installation, and an initial state
   carrying ground memory. Versions 2 and 3 keep their validators, digests and bytes.
7. **The body.** `materials` (step 1) and `edges` (the revision), each distinct answer once at
   its first probe, allowed only in v4. Materials keyed on a stable code for each material, not on
   `Debug`. The capture forwards `contact_material_edge`, logs it, and flags an identity that
   isn't 64 hex digits whether the answer is explicit or inferred; past 65 536 entries in
   either list the recording is refused, not truncated. The v4 terrain set digest covers the
   terrain references, the materials and the edges.
8. **Replay.** `begin_replay` checks every recorded material and edge at its probe once the
   terrain references match, and refuses a different answer with a typed error before
   anything is replaced. During the replay an answer the recording doesn't list (a different
   material or identity, an explicit answer where none was recorded, an edge where none was)
   stops it at that tick with the same typed error, and the engine is put back to the state it
   accepted before the tick: the replay session holds the engine's accepted state for one tick.
   Unavailable terrain waits, as today.

## Where the gate lives

The gate's tests run in `vfs-sim`'s unit tests (`ground/replay_gate.rs`, test-only), since
admission is a unit-test thread-local; they drive only the engine's public API. The gate's
installation is built there, as the harness builds it (`trainer_with_systems` with the frozen
profile and centred memory); the public factory stays step 4.

## Gates

The replay gate as frozen, nothing added or relaxed, and step 2's gates 1-3 and 5-7 again
(legacy unchanged, airborne, the prototype moved, resume, failed tick, the chart). The two
contract tests gain the positive case the proposal names, run only while admitted.
