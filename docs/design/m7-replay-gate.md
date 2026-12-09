# M7 replay gate: recording v4 (adapter step 3)

Claude, 7 December 2026. The live adapter proposal (m7-live-adapter.md) lists the replay gate
in section 10 and makes it step 3, with recording v4 (section 9). This note defines that gate
exactly, before any v4 code exists, so it's frozen before it runs, as every slice 1 gate has
been. It refines section 10's "Replay" and "Legacy" points and changes nothing in the proposal.
The proposal is still in review; if its verdict changes the design this gate assumes (the
ground memory, the chart held in it, the materials list), the note is revised before anything
runs, and says what changed and why.

## What it assumes

From the proposal, as written:

- Step 2's contact branch in `advance_with_autopilot`, with admission refused in production
  and a test-only constructor that admits the opted-in trainer (the systems trainer with the
  frozen ground profile). The gate runs through that constructor and the engine's public API
  (`step`, `reset`, `recording`, `begin_replay`, `advance`), as the v2 and v3 replay tests do.
- Recording v4 (section 9): header version 4, physics model `vectorfs-native-m7-ground-v1`;
  the body's `materials` list (step 1's `MaterialReference`s); the initial state carrying
  `FlightModelState.ground`, with the roughness chart's origin in it.
- Step 1's capture: the materials list is distinct by (tile key, content identity, material,
  inferred), keeps the first probe's position, and stops adding at 65 537 entries so an
  overflow shows.

## The world

The data terrain the lifecycle tests record over (identified tiles, so recordings can be
made), wrapped as step 1's tests wrap it, to answer `contact_material` in three regions along
the gate's taxi route: explicit asphalt in the first, explicit dirt in the second (a material
whose roughness differs, so a crossing changes both), and nothing in the third, where the
material is inferred from the canonical sample. Each explicit material has its own 64-digit
identity. The roughness field is the profile's, bound through the chart.

The route also crosses the midline between two 0.1 degree lattice nodes after contact mode
begins, so a chart chosen again anywhere after entry would differ from the one held in the
memory.

## The flights

Scripted, through the engine with the trainer's real controls (the harness's throttle hold
and pedal and brake commands):

- **Taxi**: from parked on the first region, the wheels stopped; run-up;
  taxi at 10 kt across the asphalt-dirt edge and into the inferred region, with a full-pedal
  turn and a differential-brake turn on the way; stop on full brakes. About 60 s.
- **Circuit**: the prototype's check 7 and 8 shapes in one flight: from rest on the runway's
  material, take off, leave contact mode, re-enter it on landing and roll to a stop. Contact
  mode begins twice, so the chart is chosen twice and cleared once.

## Checks

Each passes only as stated; "identical" means equal `f64` bits for every field of
`SimulationState`, its `FlightModelState` included, compared with the lifecycle tests' `bits`.

1. **Round trip.** Each flight's recording is version 4 with the M7 physics model; its bytes
   decode to an equal recording, and re-encode to the same bytes.
2. **Exact replay.** Each recording replays twice, into two fresh engines, to the source's
   state identical at every tick (a digest of each tick's bits, compared tick by tick) and at
   the end. Every tick's derived `FlightModelFrame` is equal too.
3. **Resume with the wheels turning.** The taxi is checkpointed at an accepted tick after the
   lattice midline, while rolling on dirt with the caster deflected; a fresh engine is `reset`
   to that state (public state and ground memory) and records from there. Its run is identical,
   tick for tick, to the uninterrupted taxi from the checkpoint on, and its recording replays
   exactly (check 2's terms). The circuit is checkpointed the same way while airborne between
   the two contact phases.
4. **A pause and unavailable terrain consume nothing.** During the taxi's recording, 120 calls
   of `step` while paused; and during its replay, the terrain made unavailable for 120 calls of
   `advance`,
   as `replay_waits_without_consuming_inputs_or_ticks_and_resumes` does. Neither consumes a
   tick or an input event: the replay's tick count, the engine's tick count, its state and its
   ground memory are identical before and after, and the replay then completes identically.
5. **A failed tick consumes nothing.** A test-only fault, as the prototype's check 3 injects,
   at the third substep of a tick on dirt (step 2 exposes the hook only to tests, so this check
   lives wherever the hook reaches): the step returns the typed error, the engine is paused with the
   reason, and its state, ground memory, tick count and pending input are identical to before
   the tick. Cleared and resumed, the flight continues identical to one never faulted, and its
   recording (which holds no trace of the failed tick) replays exactly.
6. **Changed dependencies fail closed.** Replaying the taxi's recording is refused, before any
   state is replaced (the target's snapshot identical before and after), with a typed error
   naming the cause, when:
   1. the world answers a different material where one was recorded (dirt as concrete);
   2. the world answers the recorded material with a different identity;
   3. the world answers nothing where an explicit material was recorded, or an explicit one
      where it was inferred;
   4. a tile's content changes under the same key (as
      `replay_rejects_changed_raster_content_under_the_same_source_tuple` does);
   5. the aircraft's roughness parameters or a material's friction or rolling coefficient
      change (the aircraft digest);
   6. the recording's initial ground memory is edited (a chart origin off the lattice, a
      caster angle, a mode bit) and only the body digest is left unrecomputed; and, with the
      digest recomputed, a chart origin off the lattice is refused by validation.
   The first three may be found during the replay rather than at its start, as unavailable
   terrain is: then the replay stops at that tick, and the engine keeps its last accepted state.
7. **Versions.** The v4 recording with its version edited to 1, 2, 3 or 5, or its physics model
   to the systems trainer's, is refused atomically. A v3 recording (or v2) whose body carries
   ground memory or materials is refused, as today. An engine without the admitted
   installation refuses a v4 recording.
8. **The materials list.** The taxi's recording lists exactly the distinct (tile, identity,
   material, inferred) answers its flight got, compared with the test's own tally of the
   wrapper's answers, each with the first probe that got it. A synthetic world answering a
   new identity for every probe fills the log past 65 536 entries; the recording is then
   refused with a typed error rather than truncated. (Step 1's request left these unobserved.)
9. **Legacy.** Unchanged and still passing at the same commit: the 13 comparison tests' 8,715
   checkpoints with the corpus's sorted SHA-256, the v2 and v3 replay tests, and the factory
   bytes and recording hashes (`legacy_trainer_factory_bytes_and_recording_hashes_are_unchanged`).

## Mutations it must catch

Run once each against the step 3 code, and reported with the results:

- Choosing the chart again at a resume rather than reading it from the memory (check 3).
- Committing the ground memory before a tick is accepted (check 5).
- Leaving the materials list out of the terrain set digest (check 6).
- Truncating the materials list at the cap rather than failing (check 8).

## Cost

The flights total about two minutes of simulated time, run five or six times over. If that
makes the gate the slowest test in a debug verify by a wide margin, the taxi may be shortened
before it first runs, keeping every crossing, turn and checkpoint above; the change and the
reason go in this note.

## Revision for step 2b (8 December), before any v4 code

Step 2b (m7-adapter-step2.md) added a second world query the contact branch reads,
`contact_material_edge`, and said step 3 logs its answers as it logs materials. This note
assumed only `contact_material`, so it changes here, before any v4 code exists, as its opening
promised. It also takes in the three notes from Antigravity's review of step 1 (handoff, "Notes
from the reviews") that bear on this gate. Nothing else changes.

- **The recording.** The body gains `edges`, beside `materials` and like it: each distinct
  edge answer (tile key, identity, the material beyond) once, at the first probe that got it,
  without the distance or the gradient, which the world's content fixes. Serde default and
  skipped when empty. The terrain set digest covers the terrain references, the materials and
  the edges. A material reference is keyed on a stable material code (a fixed number for each
  `GroundMaterial`), not on its `Debug` text. The capture flags an answer whose identity isn't
  64 hex digits whether the material is explicit or inferred (step 1 flagged only explicit
  ones).
- **The world.** The gate's world also answers the asphalt-dirt edge within 8 m of it, with its
  own 64-digit identity. The dirt-inferred change answers no edge, so the taxi crosses one
  blended change and one stepped change.
- **Check 6** gains three refusals, found at the start or during the replay as 6.1-6.3 are:
  the world answers the edge with a different identity, or with a different material beyond;
  it answers no edge where one was recorded; and it answers one where none was. Check 6.3 is
  as written: an explicit material where the recording has none at that probe is refused, read
  against the recording's materials list.
- **Check 8** covers the edges list as the materials list: exactly the distinct answers the
  taxi got, against the test's own tally of the wrapper's answers, and a world answering a new
  edge identity at every probe fills it past 65 536 entries, refused rather than truncated.
- **Mutations** gain one: leaving the edges out of the terrain set digest (check 6).

## Revision for step 3's code (8 December), before any of the gate's tests run

Two points the text above leaves open, settled before the gate's tests are written or run.
Nothing else changes.

- **Check 5's "the step returns the typed error"** follows question 4's answer, recorded in
  m7-adapter-step2.md after this note and taken into step 3's scope (m7-adapter-step3.md,
  item 4): the step returns `Ok` with a paused snapshot whose reason carries the typed
  failure, `PauseReason::GroundSolveFailed { tick, substep, reason }`. The test-only fault
  therefore fails its substep as a failed solve (`SimError::GroundSolve`, reason
  `InvalidInput`), so the engine takes that path; step 2's gates assert only that the tick
  fails, which it still does. The rest of check 5 stands as written.
- **How check 6 catches the two digest mutations.** Checks 6.1-6.6 change the world, the
  aircraft or the initial memory; none edits the recorded lists, so leaving a list out of the
  terrain set digest would only change which refusal a probe gives. Check 6 therefore also
  refuses, before anything is replaced, the taxi's recording with one recorded material's
  answer edited (and, separately, one recorded edge's), the body digest recomputed and the
  terrain set digest left as recorded: a terrain-set digest mismatch.

The refusals check 6 asserts are typed: `ReplayContactChanged { tick, tile_key, cause }`, its
cause naming the answer ("material", "material identity", "material missing", "material
unrecorded", and "edge material", "edge identity", "edge missing", "edge unrecorded"), for
6.1-6.3 and the edges; for 6.4, as the test it names does today, the replay's wait at its
first tick (`WaitingForTerrain`, naming the changed reference), consuming nothing; and
`InvalidRecording` naming the digest or the state for 6.5, 6.6 and the edited lists. Check 8's
refusal is `RecordingContactOverflow { list }`.

## Revision for step 3's point 5 (8 December), a regression assertion

Step 3's review request (`a10b2c2a`, point 5) noted a gap this gate didn't exercise: the
capture logged a material or edge the moment the world answered it, so an answer probed only
by a tick that failed, or that a replay rolled back, stayed in the recording's lists. Check 5's
"holds no trace of the failed tick" held only because its fault falls where nothing new is
probed. Check 6.3's during-replay cases do probe something new: the unlisted answer that stops
the replay belongs to the tick the session rolls back.

Check 6.3, during, gains one assertion: after the stop, the target engine's own recording lists
no material or edge that the source's recording doesn't. Unlike the rest of this gate, the
assertion was written after the defect was found and run before this revision was committed:
first on step 3's code as it stands, where it failed as the defect predicted ("ExplicitWhereInferred:
the rolled-back tick's answer stayed in the capture"), and then with the fix (m7-adapter-step3.md,
"Point 5"), where it passed. It wasn't changed between the two runs.

## Revision after step 3's review (9 December), wording only

Step 3's review (bus `8fcc745e`, point 2) kept `begin_replay` as it is and asked for this
gate's wording to match it. Check 6.6's chart edit (the chart moved 1e-7 rad off its node) is
refused by the state's validation, which `begin_replay` runs before any digest, with the
validation's own error, `InvalidInput("flight model evaluator unavailable")`, and not with an
`InvalidRecording` naming the state, as the revision for step 3's code read. Its caster and
mode-bit edits are refused by the body digest, as written. The test has asserted this since
step 3's code (m7-adapter-step3.md, "Two points against the gate's wording"); nothing in the
test changes.

## Revision after (f)'s review (9 December), before its run

Antigravity's review of the solver note's (f) (bus `5260d3de`) answered two questions about
this gate's tests. Its review also answered Claude2's question about check 5 (bus `0776ae82`),
calling the change a strict tightening. The lead relayed the answers. They make three
test-only changes, in one commit, after step 4's gates had run (m7-adapter-step4.md, "Step 4's
results"). Nothing else in the gate changes.

- **The circuit stays ignored, as slow, not blocked.** Its reason now reads "slow (about 200 s
  release, 510 s debug); must pass before any change to the contact path lands". The old
  reason, "blocked: the circuit's landing fails a contact solve (bus caf6c1ec)", stopped being
  current with (f), under which the circuit passes (m7-solver-convergence.md).
- **`replay_gate_landing_diagnosis` is removed.** It reproduced the landing's failed solve from
  before (f). The solver's own test,
  `the_mains_sideways_rows_stall_at_their_free_speeds_difference`, keeps the captured system as
  data, and the solver note's gate 9 mutations cover the regression path. Nothing else was used
  only by it: `diagnose` and `tick_context` serve the common-plane trial too, and stay.
- **Check 5 asserts what it printed.** The faulted flight's recording must equal the source's
  (`assert_eq!` on the two recordings, header and body). Since step 3 the test printed the
  comparison, and it read true on every run.

The replay gate then runs once on that commit, the circuit alone after the rest, and the run
is recorded below.

**The run** (Claude2, 9 December, 20:16 to 20:23 UTC, on `6d3939e` with a clean tree). Every
check passed:

- **The gate's tests.** 13 passed. Three were ignored by hand: the circuit, which ran alone
  next, the trial and the route.
- **Check 5.** It now asserts the equality it printed, and the assertion holds.
- **The printed lines.** Every other line is the same as step 4's gate 3 run on `adde084`.
- **The circuit, alone.** It passed in 206 s, its lines unchanged: 9,587 ticks, 9,562,951
  bytes, and resumed after tick 5,151 for the 4,436 ticks on.
