# M7 adapter step 4: admitting the installation (scope, defined before code)

Claude, 8 December 2026. Step 4 of the live adapter (m7-live-adapter.md, "Order"): lifting the
guard for the one installation, and its factory. The frames, the sensors' force and the pause on
a failed solve came forward into step 3 (m7-adapter-step3.md), so what is left here is the
admission itself, the factory and the initial state. "This step is the decision": this note
defines it, and its gates, before any step 4 code exists.

## Before any code

Step 4's code is written only when all of these hold:

- Steps 2a, 2b and 3 are approved.
- Step 3's replay gate passes in full, the circuit included. Today the circuit is blocked: its
  take-off and landing miss the contact solver's frozen limit (bus finding `caf6c1ec`; Claude2
  is investigating, and the fix comes as its own reviewed note, m7-solver-convergence.md).
  Admitting a model whose landing can pause the simulator isn't on the table.
- This note is approved, with the review's answers to the questions at the end.

Where they stand (9 December): steps 2a, 2b and 3 are approved and on main, and so is this note
(bus `a9473d95`). The circuit flies under the solver note's candidate (f), which Antigravity
approved as a design (bus `43a9b027`). Claude2 implemented it and ran its gates and the circuit
on its branch (`6ae4085`, `1be189f`; the lead reviewed it, and it is relayed for review as bus
`c845b833`). So the last condition holds on (f)'s tree. Claude2 builds step 4 on top of (f) on
its branch. The lead reviews it and relays it.

Started 9 December, before (f)'s code review came back. The lead had first meant to wait for
that review. The user asked that work go on while reviews are pending, and this note's own
conditions are met on (f)'s tree. Step 4 lands only after both (f) and step 4 are approved. If
(f)'s review changes its code, step 4's gates 3 and 4 (the replay gate and step 2's gates,
which run through the contact solve) run again on the revised tree. Each run is recorded, and
the earlier run is not replaced.

## What changes

1. **Admission by identity.** `live::admitted()` and its unit-test thread-local go. The
   engine, `advance_with_autopilot`, validation and recording v4 admit exactly the
   installation as `live::checked_installation` and `live::checked_memory` already define it
   (proposal section 1): schema version 1, model `vectorfs-native-m7-ground-v1`, revision 1, a
   ground group that validates in full, three gears, M3 systems, and memory that matches. Every
   other flight model, and memory without a definition or a definition without memory, keeps
   today's "flight model evaluator unavailable". The test-only fault hook stays test-only
   (`Admit` becomes a fault guard and nothing else).
2. **The factory.** `aircraft::trainer_m7_ground()`: `trainer_with_systems()` with the frozen
   profile (`docs/design/m7-ground-profile-revised.rs`, included into a production module
   exactly as the harness includes it, the file unchanged) as its ground definition, model
   `vectorfs-native-m7-ground-v1`, revision 1. Neither existing factory changes.
3. **The initial state.** `trim::create_state` (and `create_state_with_systems`) for the
   installation give the state its ground memory: one wheel entry per gear in the gear's order
   and IDs, the tyres not sticking and the brakes not holding, the caster and linkage centred
   at rest, no chart (it is chosen when contact mode begins). This is the harness's parked start
   (`Modes::default()`), the one every gate ran from. The proposal said "tyres sticking"; the
   harness never started that way, so the gates are the reason to follow the harness (question
   2). For any other aircraft, `create_state` is unchanged.
4. **Nothing else.** The app doesn't change: nothing it builds is the installation until step
   6's development selector. No frame, image or legacy byte changes.

## Tests whose meaning changes

Some step 2 and 3 tests assert a refusal *because* the guard is down. After step 4 the guard
is gone, so each changes as listed, and only so:

- `the_dispatcher_takes_the_branch_only_when_admitted`: the refusal half asserts instead that
  the installation with one field changed (its revision) is refused, and the branch half runs
  without an `Admit`.
- The replay gate's check 7, "an engine without the admitted installation refuses a v4
  recording": the withdrawn-admission case becomes an engine whose installation has one field
  changed (its revision), which must refuse the recording atomically.
- Every other `Admit::new()` in the gates goes, except where the fault hook needs it.
- The two contract tests in `tests/flight_model_contract.rs` don't change: their minimal
  definition has no ground group, so it is still refused.

## Gates, frozen now

1. **Legacy unchanged.** The 13 comparison tests' 8,715 checkpoints with the corpus's sorted
   SHA-256 (`821a53d7…a3a99e3`); the lifecycle tests (the v2 and v3 replays); the systems
   contract tests (the existing factories' bytes and recording hashes); the two flight model
   contract tests, unchanged.
2. **Admission in a production build.** New integration tests in `vfs-sim/tests/`, which link
   the library built without `cfg(test)`, so they see production's admission:
   - The factory's aircraft with `create_state_with_systems`'s state is accepted by
     `SimulationEngine::new_with_systems` and `from_state`, and steps.
   - Each of these single edits of the factory's definition is refused with "flight model
     evaluator unavailable" by `from_state`, `reset` and `advance`, the engine unchanged after:
     the model ID, the revision (2), the schema version (2), the ground group removed, one
     material's friction ratio, the steering group's gear ID, a fourth gear.
   - Memory with the systems trainer, and the factory's aircraft with a state stripped of its
     memory, are refused the same way.
3. **The replay gate again**, every check of m7-replay-gate.md and both revisions, the circuit
   included, through the factory's aircraft and initial state and without admission, with its
   mutations caught again.
4. **Step 2's gates again** (1-3 and 5-8, and 2b's 4a-4c), through production without
   admission, every trace identical to its last run. "Its last run" is on the tree step 4
   starts from: if the solver finding's fix (m7-solver-convergence.md) has moved the contact
   solve's bits and re-baselined these gates before step 4, the re-baselined traces are the
   reference, and the fix's own review is where any change in them is judged, not here.
5. **The factory's parked start.** From `create_state_with_systems` at rest on smooth level
   asphalt, through the engine, the static hold gate's level idle case with every criterion
   m7-static-hold.md sets for it (the hold's residual, the tyres and brakes stuck, every
   impulse within its limit, the CG's drift and speed). And airborne from the factory (the proposal's
   airborne gate): never entering contact mode, it is bit-identical to the systems trainer's
   flight from the same initial condition.
6. **Performance stays step 6's** (the release measurement on the user's M4); `production_tick_cost`
   stays ignored.

## Not in step 4

The app's development selector, the M4 measurement and the user's cockpit taxi review (step 6);
anything that changes a frame or an image; slice 4.

## Questions for review

1. Admission by identity alone, as above, or behind a runtime switch the app's selector flips?
   Identity alone keeps admission a pure function of the aircraft and the state, so a recording
   replays the same anywhere; a switch would be a second, global input that a replay depends on.
   Nothing reaches the installation except through its factory, which only tests call until
   step 6.
2. The initial memory: the harness's parked start (tyres not sticking), as proposed, or the
   proposal's "tyres sticking"? Gate 5 judges either.
3. The frozen profile included into production from `docs/design/`, as the harness includes it,
   so it stays one file; or moved into `crates/vfs-sim/src/ground/` with the harness including
   the moved file (its bytes unchanged)?
4. The tests whose meaning changes: is each new assertion at least as strong as the one it
   replaces?

## The review's answers (9 December), before any code

Antigravity approved this scope with its clarification (bus `a9473d95`, on `5fb9d64` and
`daef73e`). Its answers:

1. Admission by identity alone: a pure function of `(AircraftDefinition, SimulationState)`,
   with no hidden global state for a replay to depend on.
2. The initial memory as the harness's parked start (`Modes::default()`, tyres not sticking):
   every gate ran from it, and gate 5 checks the static hold from `create_state_with_systems`.
3. The frozen profile's place: one source file is what matters. Inside the crate (with the
   harness including the same file and a pointer left in `docs/design/`) is slightly preferred
   if `cargo package` ever runs; otherwise keeping the frozen path avoids churn. Decided at
   step 4's code: the frozen path stays, since nothing packages the crate.
4. The replaced assertions: each near-miss single-field refusal is at least as strong as the
   guard-down refusal it replaces, and gate 2's integration tests, built without `cfg(test)`,
   strengthen production's admission checks.

**Hardening, added to gate 2 here, before code.** The review asked that admission run every
rough material's definition through `Field::new`, so an installation whose roughness caps
can't support its RMS is refused at admission rather than failing at a step. That landed on
the lane ahead of step 4, from Claude2's pre-review (m7-adapter-step2.md, "Added after the
pre-review"), with a unit test. Gate 2 gains one single edit of the factory's definition among
those refused: one rough material's `maximum_gradient` made too small for its RMS. Like the
other edits, it is refused with "flight model evaluator unavailable" by `from_state`, `reset`
and `advance`, the engine unchanged after, since an installation that fails
`checked_installation` is not the installation (item 1 above).

## Clarifications before code (9 December)

Claude2's reading for step 4 raised two points that the note left open. Both are settled here,
before any code, without widening the scope.

1. **Trim isn't in step 4.** `trim_aircraft` evaluates the legacy forces, and they refuse any
   flight model. So `SimulationEngine::new`, and `new_with_systems` with a running start, still
   refuse the factory's aircraft after step 4. The note's item 3 names `create_state` and
   `create_state_with_systems` and not trim, and that stands. So:
   - Gate 2's "accepted by `new_with_systems`" means the cold-and-dark start, which builds
     its state with `create_state_with_systems`, together with
     `create_state_with_systems(Running)` given to `from_state`.
   - Gate 2 also asserts the limit: `new` and `new_with_systems(Running)` refuse the factory's
     aircraft with "flight model evaluator unavailable". That way the limit is pinned and step 6
     can't miss it.
   - Gate 5's airborne half flies both aircraft from `create_state_with_systems` at the same
     untrimmed initial condition. It is high enough that neither nears the ground in the window,
     and the gate asserts that neither enters contact mode.
   - Whether an airborne running start with the installation trims on the legacy view and then
     takes the parked memory, or is refused, is a question for step 6, where the app first
     builds the installation (m7-adapter-step6.md).
2. **How gate 2 reaches `reset` and `advance`.** `from_state` refuses an edited definition, so
   no engine can be built with one. The test builds an engine from the factory, sets its public
   `aircraft` field to the edit, and calls `reset`. It also unpauses the engine and calls
   `step`, the path the app drives. A paused engine's `step` returns its snapshot without
   checking anything, so the test must unpause it. Each call is refused, and the engine's state,
   controls and tick count are unchanged after.
   `advance` is the public `dynamics::advance`, called with the edited definition and the
   factory's state.
3. **How gate 4 judges "every trace identical to its last run".** Each of step 2's and 2b's
   gates that runs through production prints, beside its tick count, the SHA-256 of its trace
   (each tick's trace line followed by a newline). The change is test-only (`cd01c22`) and
   changes no gate's input. "The last run" is that commit's one run of those gates, on (f)'s
   code (`ea3b65f`) with the digests. Step 4's run compares every digest and every count with
   it, and each gate's own comparison with the prototype, in the same run, stays.
4. **How gate 5 reads the hold through the engine.** The engine's tick doesn't expose its
   substeps. So each tick, `live::advance_observed` runs from the engine's state with the
   controls just set, and the engine's next state must equal its result bit for bit. The
   autopilot is off, so the engine advances exactly those controls. The residuals and impulse
   shares are read from its substeps and judged with the harness's `share`. Contact mode and the
   mains' tires and brakes are read from the engine's memory, and the drift and speed from the
   engine's state. The start is `create_state_with_systems(Running)` at the harness's start.
   Full brakes at idle for 15 s, then 60 s held: the harness's level idle case.

Items 3 and 4 were agreed with the lead before any result existed (9 December, 19:31 UTC), and
both methods were fixed in commits before the run: the digests in `cd01c22`, with the
baseline run on it, and gate 5's test in `adde084`. The two items themselves were written into
this note after step 4's gated run had started on `adde084` (19:46 UTC), because the request
to record them here crossed with the run. Neither method changed after.

## Step 4's results (9 December)

Claude2. The code is `adde084`, on (f)'s tree (`ea3b65f`, with the lane merged at `ffffbc79`).
It holds what "What changes" lists and nothing else:

- admission by identity in the engine, the dispatcher, validation and recording v4;
- `aircraft::trainer_m7_ground()`, with the frozen profile `include!`d from its path in
  `docs/design/`;
- `create_state`'s parked memory (`live::parked_memory`);
- the restated tests;
- gate 2's integration tests (`tests/m7_admission.rs`) and gate 5's hold (`ground/taxi.rs`).

Gates 1-5 ran once, in that order, from 19:46 to 19:59 UTC. They ran on `adde084` with a clean
tree, in a debug build, without changing anything between them. Gate 6 has no run.

| Gate | Result |
| --- | --- |
| 1. Legacy | Passed. The 13 comparison tests passed, and their 8,715 checkpoints' sorted SHA-256 is the corpus's, `821a53d70a89f3060b37c147b7a9cf08a54a5e808ed949fd1061c2a25a3a99e3`. Lifecycle (11, the v2 and v3 replays among them), the systems contract (3) and the flight model contract (2) passed. |
| 2. Admission, in a production build | Passed: `m7_admission`'s four tests, the fourth being gate 5's airborne half. Details below. |
| 3. The replay gate | Passed. Its 13 tests passed, with the same four ignored by hand as before (the circuit, run alone next, the trial, the diagnosis and the route). Every line they printed is identical to the run on `ea3b65f`. The taxi: 7,201 ticks, 2,988,347 bytes, 1 terrain reference, 2 materials, 2 edges, 2,992 events; resumed after tick 3,110 and identical for the 4,091 ticks on; check 6.3's replays stopped at ticks 5,010 and 4,833; the faulted flight's recording was the source's byte for byte. The circuit, alone, passed in 207 s: 9,587 ticks, 9,562,951 bytes, 1 terrain reference, 1 material, 0 edges, 9,587 events; resumed after tick 5,151 and identical for the 4,436 ticks on. That is also identical to `ea3b65f`'s run. |
| 4. Step 2's gates | Passed. 15 tests passed, and `production_tick_cost` was ignored. All 30 trace digests and tick counts are identical to the last run's (`cd01c22`, clarification 3), and so is every other line the tests printed. The within-run comparisons with the prototype passed. |
| 5. The factory's parked start | Passed, details below. The hold: drift 8.46e-6 m, speed at most 3.38e-7 m/s, residual 1.3e-17 m/s, impulses within 0.083 of their limits. Airborne: 7,200 ticks bit-identical to the systems trainer's, never in contact mode. |
| 6. Performance | No run. `production_tick_cost` stays ignored (gate 4's run lists it so). |

**Gate 2 in detail.**

- **The factory's start.** `create_state_with_systems(Running)` gives the factory's aircraft the
  parked memory, field by field:
  - nose, left-main and right-main, each with its tire not sticking and its brake not holding;
  - steering on the nose, its linkage angle, caster angle and caster rate all 0;
  - no chart.

  Its other numbers, systems memory and flags are the systems trainer's bit for bit, and so are
  its controls.
- **Accepted, and steps.** `from_state` with that state, and `new_with_systems(ColdAndDark)`,
  each accepted it and stepped 120 ticks unpaused. Every tick carried the installation's frame,
  and at the end the aircraft was in contact mode with every wheel in contact.
- **The limit.** `new` and `new_with_systems(Running)` refused it with "flight model evaluator
  unavailable".
- **The eight edits.** Each was refused with that error by `from_state`, by `reset` and an
  unpaused `step` (through the engine's public `aircraft`), and by `dynamics::advance`. The
  engine's state, controls and tick count were unchanged after each call. The edits: the model
  ID, the revision (2), the schema version (2), the ground group removed, asphalt's kinetic
  friction ratio (1.5), the steering group's gear (left-main), a fourth gear, and dirt's
  maximum gradient (1e-6, too small for its RMS).
- **Memory against the aircraft.** Three pairings were refused the same way, the engine holding
  the refused pair for `step`: memory with the systems trainer, the factory's aircraft without
  its memory, and the factory's aircraft with an empty flight model state.

**What gate 2 shows about identity** (the lead's review of `adde084`, note 1). The friction and
gradient edits are refused because they fail validation (the ratio is outside 0 to 1, and the
gradient fails `Field::new`), not because they differ from the factory's numbers. Item 1 defines
admission that way: schema version 1, the model ID, revision 1, and a ground group that
validates in full. So a valid change to the profile's numbers under the same ID and revision
would be admitted. The lead has asked Antigravity whether admission should pin the profile to
the factory's bit for bit. That would be a scope change, and nothing here assumes it.

**Gate 5 in detail.**

- **The hold.** 9,000 ticks through the engine: 15 s at idle on full brakes, then 60 s held.
  Every tick, the engine's next state equaled `live::advance_observed`'s bit for bit
  (clarification 4). Through the hold the aircraft was in contact mode with the mains' tires and
  brakes stuck. Each criterion against its limit:

  | Criterion | Result | Limit |
  | --- | --- | --- |
  | The CG's drift across the plane | 8.46e-6 m | 0.02 m |
  | The CG's speed | 3.38e-7 m/s at most | 0.001 m/s |
  | The hold's residual | 1.3e-17 m/s | 1e-6 m/s |
  | Every impulse | within 0.083 of its limit | 1 + 1e-12 |

  The engine ran at 691 rpm. The harness's own level idle case, in gate 4's run, gave drift
  8.53e-6 m, speed 3.39e-7 m/s, residual 1.3e-17 m/s and 0.087. That case starts from the
  harness's neutral controls, and the factory's from the running start's controls with the
  throttle at idle.
- **Airborne.** At 3,000 m and 50 m/s, untrimmed, from `create_state_with_systems`: 7,200 ticks
  of check 1's elevator, aileron, rudder and throttle inputs through the engine. Every tick's
  state was the systems trainer's bit for bit, neither aircraft entered contact mode or crashed,
  and the factory's memory stayed its parked start. The lowest point was 2,544 m.

**Mutations.** Each ran once, after the gates, in a separate worktree at `adde084`. Each was
applied alone, run with only the tests named, and reverted; the worktree was clean after each.
Every one was caught by the test's own assertion, never by a build error.

| Mutation | Caught by | How |
| --- | --- | --- |
| Gate 3: the chart chosen again at a resume (`reset` drops the memory's chart) | Check 3 | "Taxi: the resumed run" differed from the source's. |
| Gate 3: a failed tick writes the memory of the substeps that ran | Check 5 | The state after the faulted step (tick 2,760) differed from before it. |
| Gate 3: the materials left out of the v4 terrain set digest | Check 6, the edited lists | The edited material was refused at its probe ("material"), not as a digest mismatch. |
| Gate 3: the edges left out of it | Check 6, the edited lists | Likewise, "edge material". |
| Gate 3: the materials list truncated at the cap | Check 8 | The flooded capture made a recording. |
| Gate 4: the chart chosen again every tick | Step 2's gate 7 | "held past the midline". |
| Gate 4: a failed tick's work committed (the injected fault leaves the loop) | Step 2's gate 6 | The tick no longer errs. |
| Gate 4: `false` passed for the autopilot flag in contact mode | Step 2's gate 8 | The engaged and standby systems memories were equal. |
| Gate 2: admission accepts revision 2 | Gate 2's edits; the restated dispatcher test; the restated check 7 | `from_state` accepted "the revision, 2"; the dispatcher's refusal half failed; check 7's re-digested case began a replay. |
| Gate 2: admission skips the roughness caps (no `Field::new`) | Gate 2's edits; the caps unit test | `from_state` accepted dirt's gradient edit; the unit test accepted asphalt's cap. |
| Gate 2: admission accepts the installation without its memory | Gate 2's memory pairings | `from_state` accepted the factory's aircraft without its memory. |
| Gate 2: `create_state` gives the installation no memory | Gate 2's first test | "the parked memory" was missing. |

**The tests whose meaning changed, checked for strength.**

- **The dispatcher test and check 7.** Both fail when admission accepts the revision they edit,
  as the mutation above shows. In check 7 it is the re-digested case that catches it: the plain
  case is refused by the aircraft digest before the version clause is reached.
- **The removed `Admit` guards.** The tests that held one now run admitted by identity, the same
  inputs as before. Whatever injects a fault keeps it as its fault guard: check 5's fault test,
  the failed tick's drop test, and the harness's production tick (`advance_production`), which
  step 2's gate 6 faults.
- **The contract test's positive case.** It still accepts the installation with its memory and
  refuses the minimal definition and memory without a definition. Its name still says "while
  admitted"; it stays, as renaming would be churn.

**Two notes for the record.**

- The circuit's ignore reason still reads "blocked: the circuit's landing fails a contact solve
  (bus caf6c1ec)". It is no longer current: the circuit flies on (f)'s tree, and passed above.
  The reason stays as written until Antigravity answers the question about it in `c845b833`.
- Gate 4 compares with `cd01c22`'s run of ea3b65f's code. If (f)'s review changes (f)'s code,
  gates 3 and 4 run again on the revised tree, as "Before any code" says. Each run is recorded,
  and this one is not replaced.
