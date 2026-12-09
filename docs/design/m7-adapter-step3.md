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

## Step 3's results

Items 1-8 as scoped above, behind the guard, and the replay gate's tests in
`ground/replay_gate.rs`, written to the gate as frozen with its two revisions and run once
each. Production still refuses every flight model: `live::admitted()` is false outside the unit
tests.

**What changed.**

- `validation.rs`: `checked_flight_model` takes the installation while admitted
  (`live::checked_installation`, `live::checked_memory`); everything else keeps today's
  refusal. `material.rs`: `checked_surface`, shared with the installation's check.
- `engine.rs`: the legacy views for the systems and the sensors; the sensors' force kept beside
  the state (`ground_force`), cleared on a reset and a replay's start; `PauseReason::
  GroundSolveFailed { tick, substep, reason }`, the tick committing nothing; the snapshot's
  `FlightModelFrame` from `live::frame`. The capture forwards `contact_material_edge`, logs
  edges as materials, flags an identity that isn't 64 hex digits for either list whether
  explicit or inferred, and refuses a list past 65 536 entries (`RecordingContactOverflow {
  list }`). `begin_replay` checks every recorded material and edge at its probe once the terrain
  references match; during the replay an answer the recording doesn't list stops it at that
  tick (`ReplayContactChanged { tick, tile_key, cause }`), and the session puts the engine back
  to the state it accepted before the tick.
- `recording.rs`: version 4 (header, validation, compatibility only while admitted with the
  installation and ground memory); the body's `edges` (`EdgeReference`), serde default and
  skipped when empty, like `materials`; a stable `material_code` for both; the v4 terrain set
  digest over the references, the materials and the edges (v2 and v3 unchanged); a test-only
  `redigest` for the gate's edited recordings.
- `sensors.rs`: `read_sensors_with_force`, the frame otherwise unchanged. `ground/live.rs`:
  `advance_sensed` (the tick with its mean force), `sensed_force` (the force without the tyres'
  reactions, where there's no tick's mean), `read_sensors`, `frame` and `observed` (moved from
  the harness, which now calls it). The test-only fault fails its substep as a failed solve.

**The gate's world** is the lifecycle tests' data terrain (the analytic plane, identified,
a revision changing its content under the same key), centred on the taxi's start, which is 70 m
south of the 40.05° midline between the lattice nodes at 40.0° and 40.1° N, at 75° W: explicit
asphalt to 60 m north, explicit dirt to 160 m, inferred ground beyond; the asphalt-dirt change
answered as an edge within 8 m of it, the dirt-inferred change not. The taxi (60 s): brakes and
idle to 3 s, a run-up to 8 s, a 10 kt hold; full right pedal from 85 m north until the heading
reaches 30°, 2 s straight, the left brake at 0.6 until the heading is back to 0°, straight, and
full brakes from 185 m north.

**Results**, all as frozen, on the tree committed with this note (see "The first run" below):

| Check | Result |
| --- | --- |
| 1. Round trip | Version 4, `vectorfs-native-m7-ground-v1`; 7,201 ticks, 2,988,347 bytes, 1 terrain reference, 2 materials, 2 edges, 2,992 input events; decoded equal, re-encoded to the same bytes. |
| 2. Exact replay | Twice, into fresh engines 37 m away: every tick's state bits and derived frame identical. |
| 3. Resume, the taxi | Checkpointed after tick 3,110 (on the dirt, past the midline, rolling, the caster deflected at least 0.01 rad); a fresh engine reset to it ran 4,091 ticks identical to the source's, and its recording replayed exactly. |
| 4. Pause and wait | 120 paused steps after tick 1,800 of the recording, and 120 `advance` calls at the replay's tick 1,800 with the terrain unavailable: tick counts and state unchanged; the replay then completed identically. |
| 5. Failed tick | The fault at substep 2 of tick 2,760 (23 s, on the dirt): `Ok`, paused, `GroundSolveFailed { tick: 2760, substep: 2, reason: InvalidInput }`; tick count, state and controls unchanged. Resumed, the flight was identical to the source's, and its recording equal to the source's, byte for byte; it replayed exactly. |
| 6.1-6.3, edges, at the start | Refused before anything was replaced, the target's snapshot unchanged: "material" (dirt as concrete), "material identity", "material missing", "edge identity", "edge material", "edge missing". |
| 6.3, edges, during | An explicit grass answer where the ground was inferred stopped the replay at tick 5,010 ("material unrecorded"), and an edge at the dirt-inferred change at tick 4,833 ("edge unrecorded"); each time the engine paused with the source's state after the tick before. |
| 6.4 | Content revision 1 under the same key: `WaitingForTerrain` at tick 0, nothing consumed; revision 0 published, the replay completed to the source's final state. |
| 6.5 | The asphalt's roughness RMS, friction or rolling coefficient changed by 1%: refused, "incompatible version, aircraft or duration". |
| 6.6 | A 10-tick recording from the checkpoint: the caster angle and a mode bit edited, refused by the body digest; the chart moved 1e-7 rad off its node, refused by the state's validation with the digests stale and recomputed. |
| 6, edited lists | A recorded material (dirt as concrete) and, separately, a recorded edge's material beyond edited, the body digest recomputed: "terrain-set digest mismatch". |
| 7. Versions | Versions 1, 2, 3 and 5 and the systems trainer's model refused; v3 and v2 with the lists, and with ground memory alone, refused; the systems trainer's engine refused, and the installation's engine once admission was withdrawn, its state and tick count unchanged. |
| 8. The lists | Exactly the test's tally of the world's answers, each at its first probe: asphalt and dirt, and the edge from each side. 65,537 distinct answers refused, `RecordingContactOverflow { list: "material" }` and `{ list: "edge" }`. |
| Contract tests' positive case | Admitted, the installation with its memory is accepted; the minimal definition without the ground group, memory without a definition, and the legacy evaluator on the installation stay refused. |

The eight tests took 224 s on four threads (the taxi's source run is shared).

**The circuit is blocked.** Its take-off and landing fail the frozen solver limit (finding
`caf6c1ec` on the bus: residuals 1.3-2e-6 m/s against 1e-6 in 48 sweeps, the nosewheel lightly
loaded at 27-32 m/s, with roughness and without). Its test is written and ignored with that
reason; checks 1-3 for the circuit haven't run, and step 3 isn't passed until they do.

**The taxi's margin**, measured since (8 December, by Claude2, with a test-only statistics sink
over every vfs-sim unit test, nothing changed): the taxi's worst solve has a residual of
9.24e-7 m/s, 8% inside the 1e-6 limit, so checks 1-8 pass, but narrowly, and every check
that flies the taxi shares that solve. It is the same mechanism as the circuit's failures: the
two mains' lateral rows nearly dependent, their speed mismatch (here 9.51e-7 m/s) left on one
main. The solver note (m7-solver-convergence.md) takes it with the circuit's.

Two points against the gate's wording, both settled in the test before it ran:

- 6.6's chart edit is refused by the state's validation, which `begin_replay` runs before any
  digest, with the validation's error (`InvalidInput("flight model evaluator unavailable")`),
  not an `InvalidRecording` naming the state. The revision expected `InvalidRecording` for 6.6.
- 6.5 changes the asphalt's values, the material the taxi starts on.

**Mutations**, each run with only its check's test and then reverted (the tree's fingerprint
after all five equal to before):

| Mutation | Caught by | How |
| --- | --- | --- |
| The chart chosen again at a resume: `reset` drops the memory's chart, so the next contact tick takes the CG's nearest node | Check 3 | The resumed run differed from the source's. |
| The ground memory committed before the tick is accepted: a failed tick writes the memory of the substeps that ran | Check 5 | The state after the faulted step differed from before it. |
| The materials left out of the v4 terrain set digest | Check 6, the edited lists | The edited material passed the digest and was refused at its probe ("material"), not as a terrain-set digest mismatch. |
| The edges left out of it | Check 6, the edited lists | Likewise, "edge material". |
| The materials list truncated at the cap: the capture stops adding at 65 536 entries and the recording isn't refused | Check 8 | The flooded capture made a recording. |

**Check 9, legacy**, on the same tree: the 13 comparison tests passed, and their 8,715
checkpoints' sorted SHA-256 is the corpus's, `821a53d7…a3a99e3`; the lifecycle tests (the v2 and
v3 replays among them, 11), the systems contract tests (the factory bytes and recording hashes
among them, 3) and the flight model contract tests (2) passed. Step 2's gates run in the full
verify, with the rest of the workspace.

**The first run.** The gate's tests, the mutations and check 9 first ran on the tree before one
fix. Everything passed or was caught except one flight model contract test,
`existing_recording_versions_refuse_new_flight_model_memory`: a v2 recording whose initial state
carries flight model memory must be refused with `"flight model evaluator unavailable"`, as it
always has been, and step 3's new check refused it first with `InvalidRecording`. The check
refused a recording below v4 whose initial state carries ground memory; it now refuses one below
v4 whose aircraft has a flight model (or whose body has edges), and leaves memory without a
definition to the state's validation, which refuses it as before, admitted or not. The
aircraft's clause stays: an aircraft with a flight model replays only v4, and it is the refusal
check 7's relabelled recordings meet first. The contract test was not changed. Everything above then ran
again on the fixed tree, with the same results as the first run.

## Point 5: the capture keeps only accepted ticks' answers

Raised in step 3's review request (`a10b2c2a`, point 5) and fixed since, ahead of the review's
answer, so the review can judge the fix rather than the question; reverting it is one commit if
the review prefers the lists as they were.

**The defect.** The capture logged a material or edge as soon as the world answered it, as it
logs terrain references. So a tick that failed, or that a replay rolled back, left its new
answers in the lists: an answer the accepted history never asked for, or an earlier
first-probe position than the accepted tick's. It can't break a replay (the world answers
those probes the same at `begin_replay`), but the lists stop being "the answers the recorded
flight asked for", and check 5's "no trace of the failed tick" held only where the failed tick
probed nothing new.

**The fix** (`engine.rs`): the capture notes what each step adds to the material and edge
lists, and the unidentified flag if the step raised it, from the step's start. A step that
fails before it commits its tick (an error from the sensors, the autopilot or the advance, or a
`GroundSolveFailed` pause) drops its additions; a replay's rollback (`restore`, which follows
exactly one step) drops that step's; anything else keeps them, including an accepted tick's if
the snapshot after its commit fails. Terrain references keep their legacy behavior: v2 and v3
bytes don't depend on this.

**Two gaps in the first version** (1ad11086), found re-reading it before the review and closed
in the commit after it:

- Its tick began just before the advance, after the sensors. The sensors probe materials at the
  first contact tick after an airborne one (every touchdown: the engine has no contact mean
  yet). A replay whose world changed at the touchdown point would see the unlisted answer there
  first, and the rollback would keep it. The gate can't reach this yet: the taxi's only such
  tick is tick 0, where `begin_replay`'s probes catch any change first, and the circuit's
  landing is blocked (`caf6c1ec`). So it's closed by construction: the step's start is the
  tick's.
- The unidentified flag is shared with terrain references, which are never dropped. Dropping a
  step whose material raised the flag cleared it even if a terrain reference the step kept
  lacked an identity too, and the recording would then not refuse. The capture now keeps the
  first terrain issue on its own, and a drop returns the flag to it.

**The evidence.** Check 6.3's during-replay cases gained an assertion (m7-replay-gate.md,
"Revision for step 3's point 5"): after the stop, the target's own recording lists nothing the
source's doesn't.

- Without the fix it failed, as the defect predicts: the explicit grass answer that stopped the
  replay at tick 5,010 stayed in the target's materials.
- With the fix it passed, the replays stopping at the same ticks (5,010 and 4,833) with the
  same causes.
- With the fix, every other replay gate test passed unchanged, and so did the lifecycle,
  systems contract and flight model contract tests.
- For the flag, a unit test (`engine::capture_tests`): in one step an explicit material without
  an identity, then terrain without one, and the step dropped. With the first version's drop it
  failed (the flag cleared); with the fix it passed. Check 6.3's assertion and the tests above
  ran again on the fix and passed: the replay gate's 8 (3 ignored, as before), lifecycle's
  11, the systems contract's 3 and the flight model contract's 2, with clippy clean.

**Added after the pre-review (9 December).** Claude2's advisory pre-review noted that check 6.3's
assertion proves the drop for a rolled-back replay step, but nothing proved it for a step that
fails on its own. `ground::replay_gate::a_failed_tick_drops_the_contact_answers_only_it_probed`
(Claude2's test, adopted): it faults the taxi's ticks at substep 3 one after another until a
faulted tick has met two materials and two edges the recording hadn't listed, and checks after
each that the recording lists none of that tick's new answers. With the drop after a failed
advance removed (`engine.rs`) it failed; restored, it passed. Check 5's byte
equality is untouched: it is frozen, and the pre-review's question about it (whether it should
also compare the lists) goes to the review.

The same pre-review found the v4-only clause for edges unpinned: recording.rs refuses a v3 body
carrying edges, but only flight models were tested. `ground::replay_gate::a_v3_body_carrying_edges_is_refused_by_the_systems_trainer`
rewrites the taxi's source as v3 under the systems trainer, materials cleared and no flight
model, so only its edges are v4's, and expects "material edges and flight models require
recording v4"; with the edges cleared too, that refusal goes. With the clause's edges half
removed it failed; restored, it passed.

**Added after step 3's review (9 December), its point 4.** Antigravity (bus `8fcc745e`) noted
that a replay session checks the world's answers at the recorded probes once
(`ReplaySession.probed`), so after a wait for terrain (`WaitingForTerrain`) a snapshot whose
terrain was the recording's again but whose contact answers had changed wasn't checked where
the replay resumed; the expected-set check caught it only at a tick that probed the changed
answer, if one came. The session now clears `probed` when it waits, so the answers are checked
again before the next tick runs. The test,
`ground::replay_gate::a_replay_checks_the_contact_answers_again_after_waiting_for_terrain`:
the taxi's replay runs to 15 s (tick 1,800), the tile's content changes under its key and the
replay waits, then the recording's terrain comes back with the dirt ahead answered as concrete;
the replay is refused at tick 1,800 with `ReplayContactChanged` ("material"), the engine's tick
count and state unchanged. Without the reset it was refused only at tick 2,491, when the taxi
reached the dirt, 691 ticks after the replay resumed; with it, it passed.
