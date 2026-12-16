# The airport mesh, built off the render thread

**Status: landed on main (16 December, in the fast-forward to `58bbb559`).** The gates were
frozen with this note (14 December, `3e9fee2a`), then the code followed (`aff4074a`). Antigravity
approved both (bus `97621603`, `751e7b67`). It changes no image: the headless tools build as they
do today.

## The problem

`AirportPass::prepare` runs on the render thread. When the controller's generation has moved,
it calls `rebuild`, which calls `Geometry::build_with` and then uploads the buffers. Every
frame waits for that build.
- **What moves the generation:** a new airport, a new approach, a new taxiway plan, or a new
  surface whose content under the airport's reach differs (`content_over`, part 5 step 3).
  Tiles that stream in under the reach during an approach each move it once.
- **What a build costs** (part 5 step 3, measured on the cloud VM): KBOS's generated layout
  takes 0.68 s (136,572 triangles), and KJAC's 0.06 s. In the window, each is a frame held
  that long: a visible freeze at KBOS, and a hitch at KJAC.
- m8-pavement.md's "Step 3, as built" lists it as still open.

## The proposal

**A builder thread per pass.** `AirportPass` owns one worker thread, named `airport build`.
- **Requests, latest wins.** `prepare` sees a new generation and puts the inputs in a
  one-slot mailbox (a `Mutex<Option<Request>>` with a `Condvar`). The inputs are the
  airport, the approach, the surface's `Arc`, the plan's `Arc` and the generation. A request
  waiting in the slot is replaced by a newer one, so the worker builds only the newest.
- **Results by channel.** The worker sends `(generation, Geometry)` back. A build that
  panics is caught (`catch_unwind`) and sent as a failure, which is logged once; the drawn
  mesh stays.
- **`prepare` never waits.** Each frame it takes what the channel holds and keeps the newest
  result. It uploads that result only if its generation is still the controller's current one.
  An older result is dropped. Uploading stays on the render thread (buffer creation and
  `write_buffer`).
- **The drawn mesh stays until its replacement is ready.** A runway or taxiway never vanishes
  while the ground under it refines. The exception is when the airport goes (`set_airport(None)`)
  or has no surface: then the mesh is cleared at once, as today, and any result still in flight
  is dropped.
- **Shutdown.** Dropping the pass sets a stop flag and wakes the worker. The drop doesn't join,
  so it doesn't wait on a build in progress. The worker ends after that build, and its result
  goes nowhere.

**Headless tools wait, as today.** By default `prepare` builds inline on the render thread,
exactly as `rebuild` does today. Only the window opts in to the worker, with
`AirportController::set_build_in_background(true)`.
- So `--capture-airport`, `--capture-flight`, the bench (`--bench`, `--bench-suite`) and the
  crate's GPU tests keep today's path, unchanged, and their shots depend on no thread's timing.
- `--capture-flight` has no settle loop at its shot times, so it needs this.
- *Changed while writing the code, before any gate ran:* the note first had the headless tools
  call `set_wait_for_build(true)`, with the worker as the default. The crate's eight GPU test
  files draw a frame right after setting their airport, so the default stays today's, and the
  one caller that wants the worker asks for it. No bound changes. Gate 8 reads "the default
  (inline) mode" for "wait mode", and now also checks that no worker thread starts in it.

**Settled.** `AirportController::built()` returns whether the drawn mesh is the current
generation's. Nothing reads it in this change. It's there for a later settle check, and gate 4
reads it.

**The mesh itself doesn't change.** `Geometry::build_with` is untouched. The worker calls it
with the same inputs, so its output is the same.

## Gates, frozen before code

Tests in `vfs-airport` unless stated. The builder's logic sits in a CPU-only type, so gates 2
to 6 need no GPU.

1. **Same mesh.** The worker's `Geometry` for KJAC's baked layout and for a generated layout
   (the crate's existing fixtures) is identical to an inline build's: vertices, indices, lights
   and floods, compared as bytes.
2. **No wait.** A sampler whose `sample` sleeps 2 ms makes one build take over a second. While
   it runs:
   - each poll (what `prepare` calls) returns in under 5 ms;
   - a GPU test (`Capture::for_test`, skipped without an adapter) draws a frame in under 100 ms.
3. **Latest wins.** With generation 1's build still running, requests for 2 and then 3 are
   made. The builder then builds 3 and never 2: at most two builds run, and only 3's result
   is delivered for upload. 1's result arrives and is dropped.
4. **The old mesh stays.** While generation 2 builds, `built()` is false and the drawn
   mesh is still generation 1's. When 2's result is uploaded, `built()` is true.
5. **The airport goes.** With a build in flight, `set_airport(None)` clears the mesh on the
   next `prepare`. The build's result, when it arrives, isn't uploaded.
6. **Shutdown.** Dropping the builder while a build runs returns in under 50 ms. The worker
   thread ends within 2 s of its build finishing.
7. **Headless unchanged.** `--capture-airport` at KJAC and at KBOS with
   `--generated-pavement painted`: two release runs of each binary, before and after, give the
   same PNGs. The capture exception (m8-pavement.md, 14 December) applies: a lone differing
   run is rerun, and the result is reported as it is.
8. **Wait mode is today's path.** In the default (inline) mode, the first `prepare` after a
   generation change uploads that generation's mesh before it returns, and no worker thread is
   started. A test counts the builds and checks the drawn generation.
9. **Checks.** `clippy -p vfs-airport -p vfs-app --all-targets -D warnings`, fmt, the full
   verify and the cross-check are clean.

Each of gates 2 to 6 and 8 is checked against a mutation before the review request:
- `prepare` joining the build (gate 2);
- every request built in order (gate 3);
- the mesh cleared when a build starts (gate 4);
- stale results uploaded (gate 5);
- a joining drop (gate 6);
- wait mode returning before the upload (gate 8).

## Not in this change

- Moving the kit's placement (`kit.rs`) off the render thread. It's cheaper and isn't measured
  here.
  - *14 December, measured:* it isn't cheaper. It takes about 0.65 s a placement, and at KJAC
    it recurs all through a flight. See m8-kit-placement.md.
- Settling the window's flight start on `built()`.
- Any change to what the mesh is or how it's laid.

## Questions for review

1. A thread per pass, or a shared pool? There is one pass per renderer, so the lead proposes
   a thread per pass.
2. Should the window wait for the first mesh of a new airport (a flight start), so the
   runways don't appear a moment after the ground? The lead proposes not to: terrain is still
   streaming then too, and KJAC's 0.06 s isn't visible.
