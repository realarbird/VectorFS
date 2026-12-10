# M7 adapter step 6: the M7 ground in the app (scope, defined before code)

Claude, 8 December 2026. Step 6 of the live adapter (m7-live-adapter.md, "Order"): "the app's
development selector, then the M4 measurement and the user's cockpit taxi review". Step 4
(m7-adapter-step4.md) admits the installation and gives it a factory; nothing the app builds is
the installation until this step. This note defines the app's change, the measurement and the
review before any step 6 code exists.

## Before any code

Step 6's code is written only when all of these hold:

- Step 4 has landed: its gates passed and its review approved.
- The solver finding `caf6c1ec` is fixed through its own reviewed note
  (m7-solver-convergence.md, Claude2's), and the replay gate's circuit passes. The user
  shouldn't fly a model whose take-off can pause the simulator.
- This note is approved, with the review's answers to the questions at the end.

## What changes in the app

1. **The switch.** `--m7-ground` on the command line, beside `--cold-and-dark`. It's off by
   default and in no menu: a development switch until slice 4's evidence. With it, the
   window's flights (`Flight::start`, from `fly_from`'s approach start and its cold runway
   start) fly `aircraft::trainer_m7_ground()`. Without it, they fly `trainer_with_systems()`
   exactly as now. The bench suite, `flight::flown` and every existing app test keep the
   systems trainer, so no bench shot or capture changes. While the switch is on, the window's
   title readout ends " - M7 ground", so any screenshot or report says which model flew.
2. **Its pause.** Today the simulation loop (`flight::fly`) clears any engine pause that isn't
   for terrain and steps again, and the title calls every engine pause "waiting for terrain".
   With the installation, a failed contact solve pauses the engine with
   `PauseReason::GroundSolveFailed { tick, substep, reason }` (step 3), the tick committing
   nothing. Proposed:
   - The loop keeps retrying every tick, as it does now. The pause consumes nothing, and a
     changed input (brakes released, a pedal) can let the tick solve.
   - The reason reaches the window. `Shared` carries the engine's pause reason beside the
     snapshot; the title says " - ground solve failed"; the dev panel shows the tick, substep
     and reason.
   - The terrain wait keeps its wording.

   The alternative, holding the flight until the user resumes it, is question 2. The decision
   (pause or retry) moves out of the loop into a function the tests can call.
3. **The dev panel's Ground section**, shown only with the switch: for each wheel its material
   (and whether explicit or inferred), the tyre's and brake's modes and the strut's travel;
   the caster's and linkage's angles; the roughness chart's node. Everything comes from the
   snapshot's `FlightModelFrame` (step 3), and nothing is computed in the app. Text in the dev
   panel only.
4. **Recording through the app.** The dev panel's Recording section saves and loads as now.
   With the switch, a recording is v4 and loads only with the installation
   (`Recording::from_bytes(&bytes, view.aircraft)`). A v3 recording loaded with the switch on,
   or a v4 one without it, is refused as step 3's compatibility says, and the panel shows the
   refusal as it shows any.
5. **Nothing else.** The cockpit, instruments, sound and external model read the aircraft's
   gear and the snapshot's legacy views, which the installation fills as the systems trainer's
   (step 2's mapping), and its gear is the systems trainer's. Showing the nosewheel's caster
   angle on the external model would change images, so it waits for the user's review.

## Gates, frozen now

1. **Without the switch, nothing moves.**
   - Every app test passes unchanged.
   - A lavapipe run of the bench suite gives byte-identical PNGs for all twelve shots before
     and after the change, at the same world cache.
   - Step 4's gate 1 holds: the legacy corpus, lifecycle, systems contract and flight model
     contract tests.
2. **With the switch, through the app's flight path.** New tests in `flight.rs` on the level
   test surface its tests already use, building the engine as `Flight::start` does (one
   constructor shared by both):
   - The cold runway start with the installation, 60 s on full brakes, the engine started
     through the systems and idling. No pause; the CG's drift within 0.02 m and its speed within
     0.001 m/s for the last 30 s (the static hold's criteria); every tyre and brake stuck at the
     end.
   - 30 s from that start, recorded as the app records, saved to bytes, loaded through
     `Recording::from_bytes` with the installation, and replayed through `play`: every tick's
     state bits identical.
   - The pause decision: a terrain pause stays while the ground isn't ready; a
     `GroundSolveFailed` pause retries the next tick (or holds, if question 2 says so); a crash
     stays. The title and the panel give each reason's wording.
   - The title ends " - M7 ground" with the switch and is unchanged without it.
3. **The M4 measurement**, the plan's (flight-model-m7.md, "Calibration and completion
   evidence"). A release run on the user's M4, nothing else running, of a new example in
   `vfs-sim` (`m7_tick_cost`, beside `m7_taxi_equilibrium`): a flight of the replay gate's
   circuit's shape (parked, run-up, taxi, take-off, circuit, landing, roll-out to a stop)
   through `SimulationEngine::step` on the analytic plane with the factory's aircraft. Then the
   same script with the systems trainer, as the baseline. It reports, for each:
   - the 120 Hz tick's wall time, p50, p95, p99 and maximum, over the whole flight and over its
     ground ticks alone;
   - the contact solve's own time per tick, through a `timing` feature of `vfs-sim` that is off
     by default and only reads the clock around the solve;
   - allocations per tick, from a counting allocator in the example.

   The criteria are the plan's: p99 below 6 ms is the hard ceiling, and a solver cost above
   0.5 ms per tick at p99 triggers investigation even below it. The runbook joins
   docs/m4-bench.md as its own section, with one command, and the numbers go into this note.
4. **The user's cockpit taxi review** (below). Its verdict is recorded in this note. Nothing
   is tuned during it.

## The cockpit taxi review

At KJAC, the default airport, with `--cold-and-dark --m7-ground`, and the same without the
switch for comparison, in either order:

1. Start the engine from cold and dark. Hold on the brakes at idle and at run-up power: does
   it stay put, without creep or shimmy?
2. Taxi off the runway onto a taxiway: the power it takes to start rolling, the roll at idle,
   turning with the pedals alone and with a brake, the tightest turn, stopping.
3. Grass beside the pavement: the bumps, the extra drag, crossing the edge and back.
4. Take-off: the roll, the rotation, any wander.
5. A circuit and landing: the touchdown, the roll-out, braking to a stop, turning off.

For each step: fine, or what felt wrong, in the user's words. A recording saved from the dev
panel replays the flight exactly, if something needs looking at again.

## Not in step 6

- Tuning anything the review finds: that's slice 4's calibration, or a reviewed change of
  its own.
- The caster drawn on the external model.
- The switch on by default, or offered in a menu.
- Slices 2 and 3.

## Questions for review

1. A launch switch, as proposed, or a dev panel choice applied at the next flight start? A
   flight's aircraft is fixed when it starts either way.
2. The failed-solve pause: retry every tick (proposed), or hold until the user resumes it?
   Retrying can't make anything worse, since a failed tick commits nothing. Holding makes a
   failure impossible to miss, but stops a flight that one changed input could have carried on.
3. The measurement through an example in `vfs-sim` (proposed: release, quiet, the solver's own
   cost behind a feature that is off by default), or inside the app's simulation thread (real,
   but sharing the machine with the renderer)?
4. Anything missing from the review's five steps?

## The review's answers (9 December), before any code

Antigravity approved this scope (bus `0302c4a7`, on `710e924`). Its answers, and what they add,
fixed here before any of step 6's code:

1. **A launch switch**, `--m7-ground`, as proposed: off by default, the title ending
   " - M7 ground". It keeps captures, reports and the flight's identity unambiguous.
2. **Retry every tick**, as proposed, and also **a sticky last failure**. The dev panel's
   Ground section keeps the last `GroundSolveFailed` (its tick, substep and reason) and the
   number of failed ticks since the flight started, and shows both after the flight
   recovers, so a one-tick failure during the cockpit review can't pass unseen. Gate 2's pause
   decision test gains one case: a failure, then a tick that solves; the flight is running
   again and the panel still shows the failure, with its count. The count and the line reset
   with the flight (a new start or a reset), not on recovery.
3. **The measurement through the `vfs-sim` example** `m7_tick_cost`, as proposed, with the
   `timing` feature off by default and the counting allocator in the example.
4. **The review's steps**, with two additions:
   - Steps 4 and 5 also check directional control: the rudder against differential braking
     while the take-off accelerates and through the landing roll-out (and in a crosswind, if
     one is tried).
   - If the world note's A1 (the 5% shoulder beside the pavement, m7-world-contact-surface.md)
     hasn't landed by the review, its sheet says that the aprons' edges at KJAC bank steeply
     where the pavement's blend meets the terrain, so a wheel run off an apron's edge there
     meets that bank, not the M7 model's doing.

## Open before code: the approach start's trim (added 9 December)

Found while Claude2 read for step 4 (m7-adapter-step4.md, "Clarifications before code"). The
switch flies `fly_from`'s approach start, and that start is airborne and running. So it goes
through `SimulationEngine::new_with_systems(Running)`, which trims, and `trim_aircraft`
evaluates the legacy forces, which refuse any flight model. Step 4 leaves trim as it is, so
with the switch on, the approach start would fail with "flight model evaluator unavailable".
The cold runway start is unaffected: it builds its state with `create_state_with_systems`.

Proposed, for the review before step 6's code:

- Trim the installation on its legacy view, which is the systems trainer. Airborne, the
  installation flies bit for bit as that view (step 4's gate 5), so its trim is that trim
  exactly.
- Then give the trimmed state the parked memory that `create_state` gives the installation.
- Gate 2 gains the approach start with the switch: built, trimmed to the systems trainer's
  controls bit for bit, and flown 60 s through the app's flight path without a contact tick.

The alternative is to refuse an airborne start with the installation, so that only the runway
start flies it. That is simpler, but it would leave the cockpit review's approach and landing
to be flown from the ground up.

**Approved (9 December, bus `effed86b`, on `8a254b18`):** trim on the legacy view, then the
parked memory, with the approach start added to gate 2. The review's reasoning: the trim is
exact for the ground-only installation, since step 4's gate 5 shows it flies bit for bit as
that view airborne, and it lets the cockpit review fly approaches directly. Its note for later:
keep the legacy-view trim scoped strictly to the ground-only model ID. Slice 2's strip
aerodynamics must never trim on the legacy wing.

When it starts: once (f) (m7-solver-convergence.md) and step 4 have landed. It doesn't wait
on A1 (the world note's review, bus `bc8db9cf`, answer 4).

## The plan (Claude2, 9 December)

Read for it: `flight.rs` (the starts, `Shared`, `flown`, `Flight::start`, `apply`, `play`,
`fly` and its tests), `main.rs` (`Start`, `fly_from`, the title's status and readout),
`dev.rs` (the panel's sections, Recording, the Flight section's status line), the engine's
constructors and its pause reason, `trim.rs`, `ground/live.rs` and the snapshot's
`FlightModelFrame`. The lead's answers to its questions (9 December) are in it. Each place it
departs from the approved text above is listed under "Deviations" below.

**A. One constructor.** `flight.rs` gains `pub enum Model { Systems, M7Ground }`, `Systems`
the default, whose `aircraft()` is `trainer_with_systems()` or `trainer_m7_ground()`, and
`fn engine(environment, start, condition, model)`, which is today's `new_with_systems` and
`paused = false`, returning the engine and its aircraft. `Flight::start` takes the model and
calls it; gate 2's tests call the same function. `fly_from` passes the switch, and
`--capture-flight` passes `Systems`. The cold runway start takes its gear from the model's
aircraft, which is the same gear. `flown` (the bench's) doesn't change, so no bench shot can
move through it.

**B. The switch, the pause and the sticky failure.**

- `--m7-ground` sets `Start::m7_ground`, beside `--cold-and-dark`, and the module doc names it.
- `fly`'s body for one tick (held, replay, the pause decision, the controls, the step) becomes
  `fn tick(..)`, which `fly` calls and the tests call directly, with no thread or clock.
- The pause decision is today's, unchanged, and it already retries: a terrain pause holds
  while the ground isn't ready, a crash holds, and any other pause, `GroundSolveFailed`
  included, is cleared and the tick tried again. The engine sets the reason on a failed solve
  and clears it on every committed tick.
- `tick` publishes the engine's pause reason with the snapshot, under the same lock, so the
  title can't pair one tick's snapshot with another's reason. It also keeps the ground record:
  the last failure (its tick, substep and reason) and the number of failed ticks.
- **Failed ticks** count distinct ticks: a failed tick counts once, however many retries fail
  it, since a retry commits nothing. A stuck tick already shows in the title on every attempt.
  The panel labels the count "failed ticks".
- **The record's reset rule:** it lives in the flight's `Shared`, so it resets with a new
  flight, that is a new start or `fly_from`'s restart (the dev panel's Start section, the
  review's "reset"), and with nothing else. It survives recovery, as the review's answer
  says, and a replay, so a failure before a replay stays seen. `Command::Begin`, which
  restarts the recording once terrain has arrived, doesn't reset it: nothing can fail before
  it, while the flight is held.
- The title's status chain becomes a function, in today's order, whose one new branch is a
  `GroundSolveFailed` pause: " - ground solve failed". The terrain wait keeps its words.
- The readout ends " - M7 ground" when the flight's aircraft has the installation's model ID,
  so the title names the model that flew. Without the switch the title doesn't change.

**C. The approach start's trim** (`vfs-sim`, the only change outside the app), as approved
above:

- `new_with_systems(Running)` calls a new `trim::trim_installed`. Without a flight model it is
  `trim_aircraft`, unchanged.
- With one, it first requires `live::checked_installation` (schema 1, model ID
  `vectorfs-native-m7-ground-v1`, revision 1, the profile validated). It then trims the legacy
  view, `AircraftDefinition { flight_model: None, ..a }`, which is the systems trainer, and
  gives the trimmed state `parked_memory`.
- Any other flight model is refused as today ("flight model evaluator unavailable"). Its doc
  comment gives Antigravity's note: the legacy-view trim is scoped strictly to the
  ground-only model ID, and slice 2's strip aerodynamics must never trim on the legacy wing.
- Its tests: the installation's trim is the systems trainer's bit for bit (the controls, and
  every field of the state but `flight_model`), with the parked memory. A definition that
  differs from the factory's only in its model ID, or only in its revision, is refused. The
  tests are mutation-checked: the ID check dropped, the memory left out, the installation
  trimmed as itself.
- The cold runway start doesn't trim and doesn't change.

**D. Gate 2's tests**, in `flight.rs` on the level surface its tests use, through `engine()`
and `tick()`:

1. The cold runway start with the installation: the engine started through the systems, as
   the existing cold-and-dark test starts it, then 60 s idling on full brakes. No pause; the
   CG's drift within 0.02 m and its speed within 0.001 m/s over the last 30 s; every tire and
   brake stuck at the end.
2. 30 s from that start, recorded as the app records (`Command::Record`), saved to bytes,
   loaded with `Recording::from_bytes` and the installation, and replayed through `play`:
   every tick's state identical, the ground memory's bits included (`replays_exactly`
   compares `pack` alone, which leaves the memory out). The same bytes are refused with the
   systems trainer, and a v3 recording is refused with the installation.
3. The approach start with the switch: built, its trimmed controls the systems trainer's bit
   for bit, and 60 s through `tick` without a contact tick, its legacy view the systems
   trainer's flight at every tick.
4. The pause decision: a terrain pause holds while the ground isn't ready and lifts when it
   is; a crash stays; a `GroundSolveFailed` pause is retried the next tick; and the review's
   case, a failure and then a tick that solves, after which the flight runs and the record
   still holds the failure with a count of one. The failure is set as the engine leaves one:
   `paused` and its `GroundSolveFailed` reason, the state untouched. The fault hook that fails
   a real solve is test-only inside `vfs-sim`, and the real path stays covered by the replay
   gate's check 5. Each reason's title wording and the panel's line are checked.
5. The title ends " - M7 ground" with the switch, and is unchanged without it.

**E. The dev panel's Ground section**, shown only when the flight's aircraft has the
installation. For each wheel, from the snapshot's `FlightModelFrame`: contact, material
(explicit or inferred), normal load, slip ratio, lateral slip, brake mode and steering angle.
From the snapshot's ground memory: whether the tire and brake are stuck, the linkage's and
caster's angles (and the caster's rate) and the roughness chart's node. Then the last failure
and the failed ticks. The lines come from a function the tests can call without the panel.

**F. Recording.** No code changes: the panel loads with the flight's aircraft, so with the
switch a v4 recording loads and a mismatch is refused as any refusal shows. D2 tests the path
beneath the panel.

**G. The measurement.**

- `vfs-sim` gains two features, both off by default.
- `timing` reads the clock around the contact solve (`solve` and `solve_with_stop`) into a
  per-thread total that `vfs_sim::timing::take()` returns and clears. Without the feature
  there is no clock code.
- `m7-harness` makes the gates' pilot public for the example: `Pilot`, `Pose`, `pose`, the
  power settings, and the replay gate's taxi and circuit scripts (and its lattice world, if
  that comes free). They move unchanged out of the test modules into `ground/pilot.rs`,
  compiled for tests or under the feature. It is a pure move, as `git diff --color-moved`
  shows, and the tests import from there.
- `m7_tick_cost` (an example beside `m7_taxi_equilibrium`) needs both features and counts
  allocations with a counting global allocator. Its flight is parked, run-up and taxi, then
  the replay gate's circuit itself: take-off to 50 ft, then landing to a stop.
- It flies on the analytic plane, through `SimulationEngine::step`, with the factory's
  aircraft and then the systems trainer as the baseline.
- For each, it reports:
  - the tick's wall time, p50, p95, p99 and maximum, over the whole flight and over its ground
    ticks;
  - the solve's time per tick;
  - allocations per tick.
- If the replay gate's lattice world comes free with the move, the same flight over it is a
  second row, labeled informational.
- The runbook joins `docs/m4-bench.md` as one command:
  `cargo run --release -p vfs-sim --example m7_tick_cost --features timing,m7-harness`.

**H. The bench on Claude2's machine.**

- Lavapipe is installed. A release `vectorfs --smoke` at `51a8519`, with Vulkan pointed at it,
  rendered its frames on "llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan, Cpu)" and passed its sky
  check.
- The dry run (10 December, main `92966b7`, `--frames 1`, since a shot's PNG is saved before
  its timed frames):
  - The assets and the world cache were restored from the release.
  - The suite ran: all twelve shots settled, nothing pending, about 100 s a shot and 20 min in
    all.
  - It fetched what the restored cache lacked: about 2,000 elevation tiles, land cover pieces
    and OpenFreeMap's newer planet.
- A control at the same commit, on the cache the first run had filled, gave eleven of the
  twelve PNGs byte for byte. Shot 06 (rain, short final) differed in 22 pixels at the far
  horizon, by 1 in one channel. The control also fetched 83 elevation tiles the first run
  hadn't, so which tiles are asked for, or arrive, varies from run to run.
- Two things outside any change move between runs:
  - The imagery has no disk cache, so every run fetches it.
  - OpenFreeMap can publish a newer planet between runs, and the buildings then come from it.
- Hence gate 1's revision (deviation 6). The terrain's detail materials (`detail.ktx2`, which
  the restored assets lack) are baked from the pinned ambientCG sets before gate 1's runs, so
  the bench draws what the app draws. Two bakes gave the same file byte for byte (SHA-256
  `1f2923e8...ad1640001`).
- Gate 1's "before" is step 6's base, after A1 if A1 lands first, since A1 moves KJAC's
  heights.

**I. Order**, once this plan is approved and step 4 is on main:

1. C, with its tests and mutations.
2. A and B.
3. D, E and G.
4. Gate 1: the app's tests, the bench (before, a second before, after; deviation 6), and step
   4's gate 1.
5. A full verify and the report.

Gates 3 and 4 are the user's: the M4's measurement and the cockpit review.

### Deviations from the approved text

1. **The failed ticks' reset rule**, worded in B: a new start or `fly_from`'s restart; not
   recovery, a replay or `Command::Begin`. Failed ticks count distinct ticks.
2. **The strut's travel is dropped** from the Ground section (item 3 above lists it). The
   snapshot doesn't carry it, neither the frame nor the memory, and computing it in the app
   would break "nothing is computed in the app". The normal load is shown in its place.
   Adding it to `FlightModelFrame` is a `vfs-core` change outside step 6, and a possible
   follow-up if the cockpit review asks for it.
3. **The measured flight's shape and world.** The circuit is the replay gate's own, take-off
   to 50 ft and landing, after parked, run-up and taxi: no downwind and no new pilot code. The
   gate's numbers are the analytic plane's, as gate 3 says; a lattice world row is
   informational only.
4. **Two features**: `timing`, as approved, and `m7-harness`, new, both off by default.
5. **The pilot's move** from the test modules into `ground/pilot.rs`, unchanged, so the
   example can fly it.
6. **Gate 1's bench, revised before it has ever run.** The frozen text asks for
   byte-identical PNGs before and after. The control above shows two runs at the same commit
   can differ in a shot, from the ground the network gives each run. The revision: before, a
   second before, then after, back to back on the same warmed cache. Each shot's
   after-to-before difference is judged against its before-to-before difference, and every
   shot's difference is reported by pixel count and maximum. The bench runs on lavapipe on
   Claude2's machine, every run on the same machine and the same cache.

### Step 4's gate 2 test, restated

`the_factorys_aircraft_is_admitted_from_its_initial_state_and_steps` (`tests/m7_admission.rs`)
ends by asserting that `SimulationEngine::new` and `new_with_systems(Running)` refuse the
factory, since both trim on the legacy forces; the file's doc says the same. C changes that on
purpose, as approved above: both trim on the legacy view. Restated, it asserts that both build,
with the state and controls of the systems trainer's from the same start, bit for bit, and the
parked memory; and that the factory with its revision changed, or its model ID, is still
refused there. Every other "flight model evaluator unavailable" assertion keeps its meaning,
since none of them trims: the contract tests' (`create_state`, the legacy forces, `from_state`,
`advance` and `reset`, with a definition without a ground group), the replay gate's contract
case (`from_state` and the legacy forces) and the taxi dispatcher's revision 2. Those tests
run unchanged.
