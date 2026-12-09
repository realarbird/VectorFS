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
